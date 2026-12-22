#!/usr/bin/env node
// Builds the native app (native/) as a universal `Better Harness.app`, macOS 13 minimum.
//
//   npm run bundle                the .app only, in native/target/bundle
//   npm run bundle -- --package   also the .dmg, the signed update package and latest.json, in release/
//
// npm run release calls it: nothing here touches git or GitHub.
// The name, the identifier and the executable are those of the web version (up to 0.3), so that
// its updater puts this app in its place.

import { execFileSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { homedir, tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { REPO, singleVersion } from "./rules.mjs";

export const KEY = join(homedir(), ".tauri", "better-harness.key");
const KEYCHAIN = ["-a", "better-harness", "-s", "better-harness updater key"];
export const OUT = "release";
const TARGET = "native/target";
const APP = `${TARGET}/bundle/Better Harness.app`;
const ARCHS = { arm64: "aarch64-apple-darwin", x86_64: "x86_64-apple-darwin" };
const MIN_MACOS = "13.0";
const ID = "dev.betterharness.desktop";

const run = (cmd, args, opts = {}) => String(execFileSync(cmd, args, { encoding: "utf8", stdio: ["ignore", "pipe", "inherit"], ...opts }) ?? "").trim();
const show = (cmd, args, opts = {}) => execFileSync(cmd, args, { stdio: "inherit", ...opts });
const step = (msg) => console.log(`\n▸ ${msg}`);

const plist = (version) => `<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key><string>en</string>
  <key>CFBundleLocalizations</key><array><string>en</string><string>fr</string></array>
  <key>CFBundleName</key><string>Better Harness</string>
  <key>CFBundleDisplayName</key><string>Better Harness</string>
  <key>CFBundleIdentifier</key><string>${ID}</string>
  <key>CFBundleExecutable</key><string>better-harness</string>
  <key>CFBundleIconFile</key><string>icon</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>CFBundleShortVersionString</key><string>${version}</string>
  <key>CFBundleVersion</key><string>${version}</string>
  <key>LSMinimumSystemVersion</key><string>${MIN_MACOS}</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.developer-tools</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
`;

function check(bin) {
  const archs = run("lipo", ["-archs", bin]);
  const minos = [...run("vtool", ["-show-build", bin]).matchAll(/(?:minos|LC_VERSION_MIN_MACOSX\s+cmdsize \d+\s+version) (\d+(?:\.\d+)*)/g)].map((m) => m[1]);
  console.log(`${bin.split("/").pop()}: ${archs} · macOS ${[...new Set(minos)].join(", ")} minimum`);
  for (const arch of Object.keys(ARCHS)) if (!archs.split(" ").includes(arch)) throw new Error(`${bin} is not universal (${archs}).`);
  if (!minos.length) throw new Error(`${bin}: minimum macOS version not found.`);
  for (const v of minos) {
    const [major, minor = 0] = v.split(".").map(Number);
    if (major > 13 || (major === 13 && minor > 0)) throw new Error(`${bin} requires macOS ${v}.`);
  }
}

/** The `.app`, universal and signed ad hoc. */
export function buildApp(version = singleVersion()) {
  step(`Better Harness ${version}: universal build (a few minutes)`);
  const env = { ...process.env, MACOSX_DEPLOYMENT_TARGET: MIN_MACOS };
  const manifest = ["--manifest-path", "native/Cargo.toml", "--target-dir", TARGET];
  show("cargo", ["build", "--release", "--locked", ...manifest, ...Object.values(ARCHS).flatMap((t) => ["--target", t])], { env });

  const macos = `${APP}/Contents/MacOS`;
  rmSync(APP, { recursive: true, force: true });
  mkdirSync(macos, { recursive: true });
  mkdirSync(`${APP}/Contents/Resources`);
  run("lipo", ["-create", "-output", `${macos}/better-harness`, ...Object.values(ARCHS).map((t) => `${TARGET}/${t}/release/better-harness-native`)]);

  // The bridge to the iOS simulator sits next to the executable.
  const slices = Object.keys(ARCHS).map((arch) => {
    const slice = `${TARGET}/bundle/sim-bridge-${arch}`;
    show("xcrun", ["swiftc", "-O", "-target", `${arch}-apple-macos${MIN_MACOS}`, "-o", slice, "src-tauri/helper/sim-bridge.swift"]);
    return slice;
  });
  run("lipo", ["-create", "-output", `${macos}/sim-bridge`, ...slices]);
  for (const s of slices) rmSync(s);

  copyFileSync("src-tauri/icons/icon.icns", `${APP}/Contents/Resources/icon.icns`);
  writeFileSync(`${APP}/Contents/Info.plist`, plist(version));
  run("plutil", ["-lint", `${APP}/Contents/Info.plist`]);

  step("Binary checks");
  for (const bin of ["better-harness", "sim-bridge"]) check(`${macos}/${bin}`);
  run("codesign", ["--force", "--sign", "-", `${macos}/sim-bridge`], { stdio: "pipe" });
  run("codesign", ["--force", "--sign", "-", APP], { stdio: "pipe" });
  run("codesign", ["--verify", "--deep", "--strict", APP]);
  return APP;
}

/** What a release publishes: the .dmg, the update package, its signature inside latest.json. */
export function packageApp({ version = singleVersion(), notes = "" } = {}) {
  if (!existsSync(KEY)) throw new Error(`signing key not found: ${KEY}`);
  const app = buildApp(version);
  const base = `Better-Harness_${version}_universal`;
  rmSync(OUT, { recursive: true, force: true });
  mkdirSync(OUT);

  step("Disk image");
  const stage = mkdtempSync(join(tmpdir(), "better-harness-dmg-"));
  try {
    run("ditto", [app, join(stage, "Better Harness.app")]);
    symlinkSync("/Applications", join(stage, "Applications"));
    run("hdiutil", ["create", "-quiet", "-fs", "HFS+", "-format", "UDZO", "-volname", "Better Harness", "-srcfolder", stage, `${OUT}/${base}.dmg`]);
  } finally {
    rmSync(stage, { recursive: true, force: true });
  }

  step("Signed update package");
  const archive = `${OUT}/${base}.app.tar.gz`;
  // No AppleDouble files (._x): the updaters would unpack them as real ones.
  run("tar", ["--no-xattrs", "--no-mac-metadata", "-czf", archive, "-C", `${TARGET}/bundle`, "Better Harness.app"], { env: { ...process.env, COPYFILE_DISABLE: "1" } });
  const password = process.env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD ?? run("security", ["find-generic-password", ...KEYCHAIN, "-w"]);
  run("npx", ["tauri", "signer", "sign", archive], { env: { ...process.env, TAURI_SIGNING_PRIVATE_KEY: readFileSync(KEY, "utf8"), TAURI_SIGNING_PRIVATE_KEY_PASSWORD: password } });
  const signature = readFileSync(`${archive}.sig`, "utf8").trim();
  rmSync(`${archive}.sig`);
  // The universal app serves both architectures.
  const platform = { signature, url: `https://github.com/${REPO}/releases/download/v${version}/${base}.app.tar.gz` };
  writeFileSync(
    `${OUT}/latest.json`,
    `${JSON.stringify({ version, notes, pub_date: new Date().toISOString(), platforms: { "darwin-aarch64": platform, "darwin-x86_64": platform } }, null, 2)}\n`,
  );
  return OUT;
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try {
    const made = process.argv.includes("--package") ? packageApp() : buildApp();
    console.log(`\n${made}`);
  } catch (e) {
    console.error(`bundle: ${e.message}`);
    process.exit(1);
  }
}
