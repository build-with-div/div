"""Rehearse registry installs on native machines. Never upload a release."""
from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import subprocess
import sys
import tarfile
import tomllib

if __package__ in (None, ""):
    sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from tools import skia_prebuilt
from tools.framework.check_install_flow import check_picture
from tools.licensing.vulkan_notices import REGISTRY_COPY
from tools.release import demo_notices, package_cli, registry_mirror
from tools.release import skia_archives as native, verify_crates as crates

ROOT = crates.ROOT
REVISION = "da8fc6731fc439bc3b6aa90d63506a808f806b26"
TARGETS = package_cli.TARGETS
LICENSES = ROOT / demo_notices.SKIA_COPIES
# The archive may only carry notices verified against this native build.
NATIVE_TEXTS = {
    "LICENSE-skia": "LICENSE",
    "LICENSE-brotli": "third_party/externals/brotli/LICENSE",
    "LICENSE-expat": "third_party/externals/expat/COPYING",
    "LICENSE-harfbuzz": "third_party/externals/harfbuzz/COPYING",
    "LICENSE-harfbuzz-ms-use": "third_party/externals/harfbuzz/src/ms-use/COPYING",
    "LICENSE-libjpeg-turbo.md": "third_party/externals/libjpeg-turbo/LICENSE.md",
    "LICENSE-libjpeg-turbo-README.ijg": "third_party/externals/libjpeg-turbo/README.ijg",
    "LICENSE-libpng": "third_party/externals/libpng/LICENSE",
    "LICENSE-libwebp": "third_party/externals/libwebp/COPYING",
    "LICENSE-wuffs": "third_party/externals/wuffs/LICENSE",
    "LICENSE-zlib": "third_party/externals/zlib/LICENSE",
}


def vulkan_notice() -> str:
    return (ROOT / REGISTRY_COPY).read_text(encoding="utf-8").strip()


def check_vulkan(text: str) -> None:
    # Div's own NOTICE and compositor ledger name both revisions. Only the
    # native text must be specific to the version compiled into this Skia.
    if vulkan_notice() not in text or "Vulkan headers distributed with Skia, VK_HEADER_VERSION 313" in text:
        raise ValueError("expected the registry Vulkan notices")


def archive_vulkan(meta: dict) -> bool:
    # Cargo metadata unifies optional dependencies across desktop targets.
    # Only the native key says which of those features went into this Skia.
    host = meta["target"]
    system, _ = TARGETS[host]
    suffix = "jpegd-jpege-pdf" if system == "macos" else native.SUFFIXES[system]
    if meta["key"] != f"{REVISION[:20]}-{host}-{suffix}":
        raise ValueError(f"unexpected native key on {host}: {meta['key']}")
    return "vulkan" in suffix.split("-")


def compiled_features(messages: bytes, meta: dict) -> list[str]:
    # Inspect the compiler artifacts for the app, including cached crates.
    artifacts = {}
    for line in messages.splitlines():
        item = json.loads(line)
        if item["reason"] == "compiler-artifact":
            name = item["target"]["name"]
            if name in ("ash", "skia_bindings"):
                artifacts[name] = sorted(item["features"])
    features = artifacts.get("skia_bindings")
    vulkan = archive_vulkan(meta)
    if features is None or ("vulkan" in features) != vulkan or ("ash" in artifacts) != vulkan:
        raise ValueError(f"compiled app disagrees with {meta['key']}: {artifacts}")
    return features


def check_backend_notice(text: str, meta: dict) -> None:
    if archive_vulkan(meta):
        check_vulkan(text)
    elif "Vulkan headers distributed with Skia, VK_HEADER_VERSION" in text:
        raise ValueError("unexpected Vulkan notice for a non-Vulkan build")


def notices(build: Path, skia: Path, target: str, vulkan: bool) -> str:
    components = demo_notices.skia_components(build, ROOT)
    for item in components:
        texts = []
        for name, _ in item.texts:
            if name not in NATIVE_TEXTS:
                raise ValueError(f"unreviewed native library {item.name}")
            actual = (skia / NATIVE_TEXTS[name]).read_text(encoding="utf-8")
            copy = name + "-" + crates.SKIA if name == "LICENSE-libpng" else name
            if actual != (LICENSES / copy).read_text(encoding="utf-8"):
                raise ValueError(f"review changed native notice {name}")
            texts.append((name, actual))
        if item.name == "Skia" and vulkan:
            for path in ("include/third_party/vulkan/LICENSE",
                         "third_party/externals/vulkanmemoryallocator/LICENSE.txt"):
                body = (skia / path).read_text(encoding="utf-8").strip()
                if not body or body not in vulkan_notice():
                    raise ValueError(f"review changed native notice {path}")
            texts.append(("LICENSE-vulkan", vulkan_notice()))
        item.texts = texts
    components.append(demo_notices.Component(
        name="rust-skia", version=crates.SKIA, licence="MIT",
        source="https://github.com/rust-skia/rust-skia",
        texts=[("LICENSE", (LICENSES / "LICENSE-rust-skia").read_text(encoding="utf-8"))]))
    return demo_notices.render(f"Div Skia candidate for {target}", components)


def host() -> str:
    text = subprocess.check_output(["rustc", "-vV"], text=True)
    target = next(line.split(": ")[1] for line in text.splitlines() if line.startswith("host: "))
    if target not in TARGETS:
        raise ValueError(f"no registry distribution for {target}")
    return target


def resolve(project: Path, env: dict, target: str) -> tuple[list[str], Path]:
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", target],
        cwd=project, env=env))
    packages = [p for p in metadata["packages"] if p["id"] != metadata["resolve"]["root"]]
    for item in packages:
        if item["source"] != crates.INDEX:
            raise ValueError(f"unexpected source for {item['name']}")
    binding, = [p for p in packages if p["name"] == "skia-bindings"]
    if binding["version"] != crates.SKIA:
        raise ValueError("unqualified registry binding")
    lock = tomllib.loads((project / "Cargo.lock").read_text(encoding="utf-8"))
    entry, = [p for p in lock["package"] if p["name"] == "skia-bindings"]
    if entry["checksum"] != crates.BINDINGS_SHA256:
        raise ValueError("unexpected registry binding checksum")
    folder = Path(binding["manifest_path"]).parent
    vcs = json.loads((folder / ".cargo_vcs_info.json").read_bytes())
    if vcs["git"]["sha1"] != REVISION:
        raise ValueError("unexpected registry binding revision")
    node, = [n for n in metadata["resolve"]["nodes"] if n["id"] == binding["id"]]
    return sorted(node["features"]), folder


def new(div: Path, app: Path, template: str, env: dict) -> None:
    subprocess.run([str(div), "new", app.name, "--template", template], cwd=app.parent, env=env, check=True)


def build(work: Path, div: Path, env: dict, target: str, out: Path) -> None:
    app = work / "source"
    new(div, app, "minimal", env)
    features, folder = resolve(app, env, target)
    config = app / ".cargo/config.toml"
    original = config.read_text(encoding="utf-8")
    options = tomllib.loads(original)["env"]["SKIA_GN_ARGS"]
    if options != native.gn_args(target):
        raise ValueError(f"source profile differs from CI on {target}")
    # The ordinary registry route first asks for its binary key, then
    # compiles from source if the local file is absent. Never force Git.
    config.write_text(original.replace("FORCE_SKIA_BUILD = '1'", ""), encoding="utf-8")
    env = dict(env, SKIA_BINARIES_URL="file://missing-div-candidate/{key}")
    compiled = work / "native"
    result = skia_prebuilt.run_cargo(["build", "--locked", "--package", "skia-bindings",
                                      "--target-dir", str(compiled)], env, app)
    if result.returncode:
        raise ValueError("registry Skia source build failed")
    output = skia_prebuilt.skia_out_dir(result.stdout)
    log, = [text for folder_out, text in skia_prebuilt.skia_runs_since(compiled, 0) if folder_out == output]
    match = skia_prebuilt.TRYING.search(log)
    if not match or match[1] != crates.SKIA or skia_prebuilt.INSTALLED in log:
        raise ValueError("expected the registry key followed by a fresh native compile")
    native.check_options(native.ninja_says(output, "commands", "skia"), options, target)
    native.check_path_length(output, ROOT / "crates/div-cli/src/path_length.rs")
    runtime = {"macos": platform.mac_ver()[0]} if target.endswith("-darwin") else native.libraries_here(target)
    meta = {
        "target": target, "rust_skia": REVISION, "skia_bindings": crates.SKIA,
        "crate_sha256": crates.BINDINGS_SHA256, "key": match[2], "gn_args": options,
        "features": features, "compiler": skia_prebuilt.compiler_identity(), **runtime,
        "div": subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip(),
    }
    native.pack(output, "", meta, out, notice_text=notices(output, folder / "skia", target, archive_vulkan(meta)))


def lock_data(archives: list[tuple[Path, dict]], base: str, targets: set[str]) -> dict:
    if sorted(m["target"] for _, m in archives) != sorted(targets):
        raise ValueError("expected exactly one archive for each requested host")
    entries = []
    for archive, meta in archives:
        if (meta.get("skia_bindings"), meta["rust_skia"], meta.get("crate_sha256")) != (
                crates.SKIA, REVISION, crates.BINDINGS_SHA256):
            raise ValueError("wrong registry source")
        if meta["gn_args"] != native.gn_args(meta["target"]) or "textlayout" in meta["features"]:
            raise ValueError("wrong native profile")
        with tarfile.open(archive, "r:gz") as tar:
            check_backend_notice(tar.extractfile(f"{native.FOLDER}/{native.NOTICES}").read().decode(), meta)
        entries.append(native.entry_of(archive, meta, base.rstrip("/") + "/" + archive.name))
    return {"rust_skia": REVISION, "skia_bindings": crates.SKIA,
            "archives": sorted(entries, key=lambda a: a["target"])}


def template_env(env: dict, target: str, template: str) -> dict:
    # The networking stack builds ring with clang on Windows ARM64.
    # Keep the minimal app independent of LLVM and keep Ninja disabled for all three.
    if target != "aarch64-pc-windows-msvc" or template == "minimal":
        return env
    clang = Path(os.environ["ProgramFiles"]) / "LLVM/bin/clang.exe"
    if not clang.is_file():
        raise ValueError(f"Windows ARM64 networking apps require {clang}")
    return dict(env, PATH=str(clang.parent) + os.pathsep + env["PATH"])


def use(work: Path, div: Path, env: dict, target: str, artifacts: Path, out: Path) -> None:
    archives = native.read_run(artifacts)
    (tarball, meta), = archives
    server, requests = native.serve(tarball.parent)
    try:
        lock = work / "skia-archives.lock"
        data = lock_data(archives, f"http://127.0.0.1:{server.server_port}", {target})
        lock.write_text(json.dumps(data, indent=2), encoding="utf-8")
        target_dir = work / "apps"
        env = native.without_skia_tools(dict(env, DIV_SKIA_LOCK=str(lock),
                                            CARGO_TARGET_DIR=str(target_dir)), work / "empty")
        # If downloading silently falls back to compiling native sources, fail.
        env["SKIA_NINJA_COMMAND"] = str(work / "no-ninja")
        frames = {}
        clean_env = env
        for template in native.TEMPLATES:
            env = template_env(clean_env, target, template)
            app = work / ("demo_" + template)
            new(div, app, template, env)
            features, _ = resolve(app, env, target)
            if features != meta["features"]:
                raise ValueError(f"wrong native feature set for {template}")
            config = tomllib.loads((app / ".cargo/config.toml").read_text(encoding="utf-8"))["env"]
            if "FORCE_SKIA_BINARIES_DOWNLOAD" in config or "SKIA_BINARIES_URL" not in config:
                raise ValueError(f"{template} did not select the registry archive")
            messages = subprocess.check_output(
                ["cargo", "build", "--locked", "--offline", "--message-format=json-render-diagnostics"],
                env=env, cwd=app)
            compiled = compiled_features(messages, meta)
            first = app / "debug.png"
            subprocess.run(["cargo", "run", "--locked", "--offline"], env=dict(env, DIV_RENDER_PNG=str(first)),
                           cwd=app, check=True)
            subprocess.run([str(div), "build", "--locked", "--folder", "app"], env=env, cwd=app, check=True)
            dist = app / "dist/app"
            text = (dist / native.NOTICES).read_text(encoding="utf-8")
            if not all(s in text for s in ("rust-skia Contributors", "1995-2026", "HarfBuzz")):
                raise ValueError("missing registry notices in the packaged app")
            check_backend_notice(text, meta)
            second = app / "release.png"
            subprocess.run([str(dist / (app.name + native.EXE))], cwd=dist,
                           env=dict(env, DIV_RENDER_PNG=str(second)), check=True, timeout=90)
            image = first.read_bytes()
            if second.read_bytes() != image:
                raise ValueError(f"release frame differs for {template}")
            frames[template] = dict(check_picture(image), sha256=hashlib.sha256(image).hexdigest(),
                                    compiled_features=compiled)
        runs = skia_prebuilt.skia_runs_since(target_dir, 0)
        if not requests or len(runs) < 2:
            raise ValueError("missing native download or debug/release installation")
        for folder, log in runs:
            if skia_prebuilt.INSTALLED not in log or "FULL BUILD" in log:
                raise ValueError("native build did not install the archive")
            for name, digest in meta["files"].items():
                if skia_prebuilt.sha256_file(folder / name) != digest:
                    raise ValueError(f"installed file differs from archive: {name}")
        report = dict(target=target, cli=version(), frames=frames, sha256=data["archives"][0]["sha256"],
                      commit=meta["div"], downloads=len(requests), installs=len(runs))
        out.mkdir(parents=True, exist_ok=True)
        (out / f"{target}.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    finally:
        server.shutdown()
        server.server_close()


def version() -> str:
    return tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))["workspace"]["package"]["version"]


def install_cli(work: Path, env: dict) -> Path:
    """Exercise the documented install against the isolated registry before creating an app."""
    home = Path(env["CARGO_HOME"])
    div = home / "bin" / ("div" + native.EXE)
    install_env = dict(env, CARGO_TARGET_DIR=str(work / "c"), CARGO_INSTALL_ROOT=str(home))
    subprocess.run(["cargo", "install", "--locked", "--version", "=" + version(), "div-cli"],
                   cwd=work, env=install_env, check=True)
    actual = subprocess.check_output([str(div), "--version"], env=env, cwd=work, text=True).strip()
    if actual != "div " + version():
        raise ValueError(f"unexpected installed CLI: {actual}")
    return div


def main() -> None:
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("action", choices=["build", "use"])
    p.add_argument("--work", required=True, type=Path)
    p.add_argument("--out", required=True, type=Path)
    p.add_argument("--artifacts", type=Path)
    args = p.parse_args()
    work, target = args.work.resolve(), host()
    work.mkdir(parents=True, exist_ok=False)
    source = work / "src"
    crates.stage(source)
    crates.package(source, work / "p", verify=False)
    home = work / "home"
    registry_mirror.prepare(source, work / "p/package", home)
    env = native.project_env(CARGO_HOME=str(home))
    div = install_cli(work, env)
    if args.action == "build":
        build(work, div, env, target, args.out.resolve())
    else:
        if not args.artifacts:
            p.error("--artifacts required for use")
        use(work, div, env, target, args.artifacts.resolve(), args.out.resolve())


if __name__ == "__main__":
    main()
