//! The rules of Ember Catch, with no drawing and no input plumbing.
//!
//! Embers and cinders fall from the top of the field. Slide the basket
//! left and right: an ember caught scores a point, an ember that reaches the
//! ground costs a life, and a cinder caught costs a life. The game ends with
//! the third life.
//!
//! The world advances in fixed steps of [`STEP_MS`]; [`Game::frame`] turns
//! the time between two display frames into whole steps and returns how far
//! the leftover time reaches into the next step, so drawing can blend the
//! last two states.
//!
//! Original work.

/// The field's width in canvas pixels.
pub const WIDTH: f64 = 480.0;
/// The field's height in canvas pixels.
pub const HEIGHT: f64 = 360.0;
/// The length of one simulation step in milliseconds (100 steps a second).
pub const STEP_MS: f64 = 10.0;
/// The most time one display frame may feed the simulation, so a stalled
/// frame does not make it run for seconds to catch up.
pub const MAX_FRAME_MS: f64 = 250.0;
/// The basket's width.
pub const BASKET_WIDTH: f64 = 64.0;
/// The basket's height.
pub const BASKET_HEIGHT: f64 = 12.0;
/// The basket's top edge.
pub const BASKET_TOP: f64 = HEIGHT - 24.0;
/// How far the basket moves in one step while a direction key is held.
pub const BASKET_SPEED: f64 = 4.0;
/// The side of a falling piece's square.
pub const PIECE_SIZE: f64 = 16.0;
/// The step of a round at which the first piece appears.
pub const FIRST_SPAWN_STEP: u64 = 30;
/// Steps between two pieces at score 0; each point shortens it by one step.
pub const SPAWN_INTERVAL: u64 = 45;
/// The shortest interval between two pieces.
pub const MIN_SPAWN_INTERVAL: u64 = 18;
/// Lives at the start of a round.
pub const LIVES: u32 = 3;

/// A xorshift32 generator: small, fast and the same on every machine.
#[derive(Clone, Debug)]
pub struct Rng(u32);

impl Rng {
    /// A generator for `seed`; zero, which xorshift cannot leave, becomes 1.
    pub fn new(seed: u32) -> Self {
        Self(if seed == 0 { 1 } else { seed })
    }

    /// The next 32-bit value.
    pub fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }

    /// A value in `0..n`.
    pub fn below(&mut self, n: u32) -> u32 {
        self.next_u32() % n
    }
}

/// The seed of a round: every round of one game session differs, and the
/// whole session follows from the session's seed.
pub fn round_seed(seed: u32, round: u32) -> u32 {
    seed.wrapping_add(round.wrapping_mul(0x9E37_79B9))
}

/// What a falling piece does when caught.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Scores a point when caught; costs a life when it lands.
    Ember,
    /// Costs a life when caught; harmless when it lands.
    Cinder,
}

/// A falling piece. `y` is its top edge; `previous_y` is where it was one
/// step earlier, for drawing between steps.
#[derive(Clone, Debug, PartialEq)]
pub struct Piece {
    /// What it is.
    pub kind: Kind,
    /// The left edge.
    pub x: f64,
    /// The top edge.
    pub y: f64,
    /// The top edge one step ago.
    pub previous_y: f64,
    /// How far it falls each step.
    pub speed: f64,
}

/// Where the game is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// The title card, before the first round.
    Title,
    /// A round is being played.
    Playing,
    /// The round ended; the result card shows.
    Over,
}

/// The whole game.
#[derive(Clone, Debug)]
pub struct Game {
    /// The session's seed.
    pub seed: u32,
    /// Rounds started so far.
    pub round: u32,
    /// Where the game is.
    pub phase: Phase,
    /// Embers caught this round.
    pub score: u32,
    /// The best score of the session.
    pub best: u32,
    /// Lives left.
    pub lives: u32,
    /// The basket's left edge.
    pub basket_x: f64,
    /// The basket's left edge one step ago.
    pub previous_basket_x: f64,
    /// The pieces in flight, oldest first.
    pub pieces: Vec<Piece>,
    /// Steps run this round.
    pub step: u64,
    /// The step at which the next piece appears.
    pub next_spawn: u64,
    /// Whether the left key is held.
    pub left: bool,
    /// Whether the right key is held.
    pub right: bool,
    rng: Rng,
    last_time: Option<f64>,
    accumulator: f64,
}

impl Game {
    /// A game on its title card.
    pub fn new(seed: u32) -> Self {
        let start = (WIDTH - BASKET_WIDTH) / 2.0;
        Self {
            seed,
            round: 0,
            phase: Phase::Title,
            score: 0,
            best: 0,
            lives: LIVES,
            basket_x: start,
            previous_basket_x: start,
            pieces: Vec::new(),
            step: 0,
            next_spawn: FIRST_SPAWN_STEP,
            left: false,
            right: false,
            rng: Rng::new(seed),
            last_time: None,
            accumulator: 0.0,
        }
    }

    /// Starts a round from the title or result card; does nothing during a
    /// round.
    pub fn start(&mut self) {
        if self.phase == Phase::Playing {
            return;
        }
        self.round += 1;
        let start = (WIDTH - BASKET_WIDTH) / 2.0;
        self.phase = Phase::Playing;
        self.score = 0;
        self.lives = LIVES;
        self.basket_x = start;
        self.previous_basket_x = start;
        self.pieces.clear();
        self.step = 0;
        self.next_spawn = FIRST_SPAWN_STEP;
        self.rng = Rng::new(round_seed(self.seed, self.round));
        self.accumulator = 0.0;
    }

    /// Feeds the time of a display frame, runs the steps it covers, and
    /// returns the blend factor in `0..1` between the previous and the
    /// current step. The first frame only sets the clock.
    pub fn frame(&mut self, time_ms: f64) -> f64 {
        let elapsed = match self.last_time.replace(time_ms) {
            Some(last) => (time_ms - last).clamp(0.0, MAX_FRAME_MS),
            None => 0.0,
        };
        if self.phase != Phase::Playing {
            self.accumulator = 0.0;
            return 0.0;
        }
        self.accumulator += elapsed;
        while self.accumulator >= STEP_MS && self.phase == Phase::Playing {
            self.accumulator -= STEP_MS;
            self.update();
        }
        if self.phase == Phase::Playing {
            self.accumulator / STEP_MS
        } else {
            0.0
        }
    }

    /// One fixed step of a round.
    pub fn update(&mut self) {
        self.previous_basket_x = self.basket_x;
        let direction = f64::from(i8::from(self.right) - i8::from(self.left));
        self.basket_x = (self.basket_x + direction * BASKET_SPEED).clamp(0.0, WIDTH - BASKET_WIDTH);

        self.step += 1;
        if self.step == self.next_spawn {
            let x = f64::from(self.rng.below((WIDTH - PIECE_SIZE) as u32 + 1));
            let kind = if self.rng.below(4) == 0 {
                Kind::Cinder
            } else {
                Kind::Ember
            };
            let speed = f64::from(2 + self.rng.below(2));
            self.pieces.push(Piece {
                kind,
                x,
                y: -PIECE_SIZE,
                previous_y: -PIECE_SIZE,
                speed,
            });
            let interval = SPAWN_INTERVAL
                .saturating_sub(u64::from(self.score))
                .max(MIN_SPAWN_INTERVAL);
            self.next_spawn = self.step + interval;
        }

        let basket = self.basket_x;
        let mut score = self.score;
        let mut lives = self.lives;
        self.pieces.retain_mut(|piece| {
            piece.previous_y = piece.y;
            piece.y += piece.speed;
            let caught = piece.x < basket + BASKET_WIDTH
                && basket < piece.x + PIECE_SIZE
                && piece.y < BASKET_TOP + BASKET_HEIGHT
                && BASKET_TOP < piece.y + PIECE_SIZE;
            if caught {
                match piece.kind {
                    Kind::Ember => score += 1,
                    Kind::Cinder => lives = lives.saturating_sub(1),
                }
                return false;
            }
            if piece.y >= HEIGHT {
                if piece.kind == Kind::Ember {
                    lives = lives.saturating_sub(1);
                }
                return false;
            }
            true
        });
        self.score = score;
        self.lives = lives;
        self.best = self.best.max(score);
        if self.lives == 0 {
            self.phase = Phase::Over;
            self.left = false;
            self.right = false;
        }
    }

    /// Where to draw the basket's left edge at blend factor `alpha`.
    pub fn basket_at(&self, alpha: f64) -> f64 {
        self.previous_basket_x + (self.basket_x - self.previous_basket_x) * alpha
    }
}

impl Piece {
    /// Where to draw its top edge at blend factor `alpha`.
    pub fn y_at(&self, alpha: f64) -> f64 {
        self.previous_y + (self.y - self.previous_y) * alpha
    }
}
