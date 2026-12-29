//! Runs the targets on random changes of their seeds, on every system and
//! with the stable toolchain. It does not see what an input reaches, so
//! libFuzzer finds more; this finds enough to be worth a minute before one
//! has to set that up. Where libFuzzer ran before, what it kept in `corpus/`
//! is changed too.

use crate::seeds::{fuzz, listed, Listed};
use std::fs;
use std::panic::{self, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The most time one input may take. A debug build is slow, so this is far
/// above what a sound input needs.
const SLOWEST: Duration = Duration::from_secs(20);
/// The stack of the main thread on Linux, where libFuzzer runs its targets.
const STACK: usize = 8 << 20;
const POOL: usize = 256;

/// A xorshift generator: the same seed gives the same inputs.
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, count: usize) -> usize {
        ((self.next() >> 16) % count as u64) as usize
    }

    /// A place in `bytes`, or its end.
    fn place(&mut self, bytes: &[u8]) -> usize {
        self.below(bytes.len() + 1)
    }

    /// A range of `bytes`, short more often than long.
    fn range(&mut self, bytes: &[u8]) -> std::ops::Range<usize> {
        let start = self.place(bytes);
        let most = 1 << self.below(8);
        start..(start + self.below(most + 1)).min(bytes.len())
    }
}

fn words(dictionary: &str) -> Vec<Vec<u8>> {
    if dictionary == "-" {
        return Vec::new();
    }
    let path = fuzz().join(format!("dictionaries/{dictionary}.dict"));
    fs::read_to_string(path)
        .unwrap()
        .lines()
        .filter_map(|line| line.strip_prefix('"')?.strip_suffix('"'))
        .map(|word| {
            let mut bytes = Vec::new();
            let mut rest = word.as_bytes();
            while let Some((first, after)) = rest.split_first() {
                rest = after;
                if *first != b'\\' {
                    bytes.push(*first);
                } else if let Some(hex) = rest.strip_prefix(b"x") {
                    let hex = std::str::from_utf8(&hex[..2]).unwrap();
                    bytes.push(u8::from_str_radix(hex, 16).unwrap());
                    rest = &rest[3..];
                } else {
                    bytes.push(rest[0]);
                    rest = &rest[1..];
                }
            }
            bytes
        })
        .collect()
}

/// The inputs that libFuzzer kept for a target.
fn kept(name: &str) -> Vec<PathBuf> {
    let Ok(folder) = fs::read_dir(fuzz().join("corpus").join(name)) else {
        return Vec::new();
    };
    let mut kept: Vec<_> = folder.map(|entry| entry.unwrap().path()).collect();
    kept.sort();
    kept
}

/// Change `bytes` in one place.
fn change(bytes: &mut Vec<u8>, random: &mut Random, words: &[Vec<u8>], pool: &[Vec<u8>]) {
    match random.below(8) {
        0 if !bytes.is_empty() => {
            let place = random.below(bytes.len());
            bytes[place] = random.next() as u8;
        }
        1 => {
            let place = random.place(bytes);
            bytes.insert(place, random.next() as u8);
        }
        2 => {
            let range = random.range(bytes);
            bytes.drain(range);
        }
        3 => {
            let copy = bytes[random.range(bytes)].to_vec();
            let place = random.place(bytes);
            bytes.splice(place..place, copy);
        }
        4 => {
            let other = &pool[random.below(pool.len())];
            let part = other[random.range(other)].to_vec();
            let range = random.range(bytes);
            bytes.splice(range, part);
        }
        _ if !words.is_empty() => {
            let word = words[random.below(words.len())].iter().copied();
            let place = random.place(bytes);
            let end = if random.below(2) == 0 {
                place
            } else {
                (place + word.len()).min(bytes.len())
            };
            bytes.splice(place..end, word);
        }
        _ => {
            let place = random.place(bytes);
            let more: Vec<_> = (0..random.below(8)).map(|_| random.next() as u8).collect();
            bytes.splice(place..place, more);
        }
    }
}

/// Where and how a run ended, if not well.
fn failure(run: fn(&[u8]), bytes: &[u8], place: &Mutex<String>) -> Option<String> {
    let started = Instant::now();
    if panic::catch_unwind(AssertUnwindSafe(|| run(bytes))).is_err() {
        return Some(place.lock().unwrap().clone());
    }
    (started.elapsed() > SLOWEST / 4).then(|| "slow".to_owned())
}

/// Take away what the failure at `place` does not need.
fn shrink(run: fn(&[u8]), bytes: &[u8], seen: &str, place: &Mutex<String>) -> Vec<u8> {
    let started = Instant::now();
    let mut bytes = bytes.to_vec();
    let mut part = bytes.len() / 2;
    while part > 0 {
        let mut start = 0;
        while start + part <= bytes.len() && started.elapsed() < Duration::from_secs(20) {
            let mut shorter = bytes.clone();
            shorter.drain(start..start + part);
            // On a new thread: a panic can leave the old one's state half changed.
            let again = std::thread::scope(|scope| {
                let run = || failure(run, &shorter, place);
                let thread = std::thread::Builder::new().stack_size(STACK);
                thread.spawn_scoped(scope, run).unwrap().join().unwrap()
            });
            if again.as_deref() == Some(seen) {
                bytes = shorter;
            } else {
                start += part;
            }
        }
        part /= 2;
    }
    bytes
}

/// The input that runs now, and since when.
type Running = Arc<Mutex<Option<Instant>>>;

struct Runner {
    target: Listed,
    run: fn(&[u8]),
    artifacts: PathBuf,
    running: Running,
    place: Arc<Mutex<String>>,
}

impl Runner {
    /// Run changed inputs until `end`, or until one fails.
    fn search(
        &self,
        random: &mut Random,
        end: Instant,
        known: &[String],
    ) -> (usize, Option<String>) {
        let words = words(&self.target.dictionary);
        let mut pool: Vec<Vec<u8>> = self
            .target
            .seeds()
            .into_iter()
            .chain(kept(&self.target.name))
            .map(|path| fs::read(path).unwrap())
            .collect();
        let mut runs = 0;
        while Instant::now() < end {
            let mut bytes = pool[random.below(pool.len())].clone();
            for _ in 0..1 + random.below(8) {
                change(&mut bytes, random, &words, &pool);
            }
            bytes.truncate(self.target.longest);
            // An input that ends the process stays here.
            fs::write(self.artifacts.join("running"), &bytes).unwrap();
            *self.running.lock().unwrap() = Some(Instant::now());
            let seen = failure(self.run, &bytes, &self.place);
            runs += 1;
            if let Some(seen) = seen {
                if !known.contains(&seen) {
                    *self.running.lock().unwrap() = None;
                    let small = shrink(self.run, &bytes, &seen, &self.place);
                    let name: String = seen
                        .chars()
                        .take_while(|character| *character != ' ')
                        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                        .collect();
                    fs::write(self.artifacts.join(&name), &small).unwrap();
                    println!("{seen}\n  {name}: {:?}", String::from_utf8_lossy(&small));
                }
                *self.running.lock().unwrap() = None;
                return (runs, Some(seen));
            }
            *self.running.lock().unwrap() = None;
            if pool.len() < POOL {
                pool.push(bytes);
            } else if random.below(8) == 0 {
                let place = random.below(POOL);
                pool[place] = bytes;
            }
        }
        (runs, None)
    }
}

/// Run each target of `DIV_FUZZ_TARGETS` (all, without it) for
/// `DIV_FUZZ_SECONDS` seconds, from the random seed `DIV_FUZZ_SEED`.
#[test]
#[ignore = "takes as long as it is told to"]
fn random_inputs() {
    let variable = |name: &'static str| std::env::var(name).ok();
    let seconds = variable("DIV_FUZZ_SECONDS").map_or(10, |value| value.parse().unwrap());
    let seed = variable("DIV_FUZZ_SEED").map_or(1, |value| value.parse().unwrap());
    let wanted = variable("DIV_FUZZ_TARGETS").unwrap_or_default();
    let place = Arc::new(Mutex::new(String::new()));
    let hook_place = Arc::clone(&place);
    panic::set_hook(Box::new(move |info| {
        let message = info.payload();
        let message = message
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| message.downcast_ref::<&str>().copied())
            .unwrap_or_default();
        let at = info.location().map(ToString::to_string).unwrap_or_default();
        *hook_place.lock().unwrap() = format!("{at} {}", message.lines().next().unwrap_or(""));
        if variable("RUST_BACKTRACE").is_some() {
            println!("{}", std::backtrace::Backtrace::force_capture());
        }
    }));
    let running = Running::default();
    let watched = Arc::clone(&running);
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(1));
        let since = *watched.lock().unwrap();
        if since.is_some_and(|since| since.elapsed() > SLOWEST) {
            println!("the input in artifacts/<target>/running takes too long");
            std::process::exit(1);
        }
    });
    let mut failures = 0;
    for target in listed() {
        let chosen = wanted.is_empty() || wanted.split(' ').any(|name| name == target.name);
        let Some(run) = crate::target(&target.name).filter(|_| chosen) else {
            continue;
        };
        let artifacts = fuzz().join("artifacts").join(&target.name);
        fs::create_dir_all(&artifacts).unwrap();
        println!("== {}", target.name);
        let runner = Runner {
            target,
            run,
            artifacts,
            running: Arc::clone(&running),
            place: Arc::clone(&place),
        };
        let end = Instant::now() + Duration::from_secs(seconds);
        let mut random = Random(seed);
        let mut known: Vec<String> = Vec::new();
        let mut runs = 0;
        while Instant::now() < end {
            // A panic can leave a thread's state half changed, so what
            // follows one runs on a new thread.
            let (more, seen) = std::thread::scope(|scope| {
                std::thread::Builder::new()
                    .stack_size(STACK)
                    .spawn_scoped(scope, || runner.search(&mut random, end, &known))
                    .unwrap()
                    .join()
                    .unwrap()
            });
            runs += more;
            known.extend(seen.filter(|seen| !known.contains(seen)));
        }
        println!("{runs} runs, {} failures", known.len());
        failures += known.len();
    }
    let _ = panic::take_hook();
    assert_eq!(failures, 0, "see artifacts/");
}
