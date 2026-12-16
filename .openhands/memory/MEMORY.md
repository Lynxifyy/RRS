# Memory index — CaramelClient + RoadLoader

## Bedrock-Offsets (`Lynxifyy/Bedrock-Offsets`)

- Rust `offset_core` + Kotlin Compose app; all tooling is `tools/offsetctl` (Python helpers gone).
- A `type_info` with no vtable row is still a class: read its name pointer at `+8` and keep the
  base edge (`rtti::type_info_identity`, used by `resolve_bases`). Without this
  `LoopbackPacketSender.bases` is empty even though RTTI knows `PacketSender`.
- Slot budget: max 2 GiB (2,796,202 rows), unknown memory 256 MiB (349,525 rows), budget is
  free/4. Collection is priority-ordered (packet/sender, commands, client core) and truncation is
  counted in `coverage.internal` (`slotsLost`, `truncationCause`).
- Verification is evidence-based: `status` alone is not identification; read `evidence`
  (`symbol`, `symbol_near`, `rtti_slot`, `boundary`, `behavioural`). `signatureUnique` is exact-mask
  uniqueness, not a proof of the byte-granular `signature` string.
- `targets.json` + `offsetctl targets` resolves a class/slot/role; `offsetctl cross-build` is the
  evidence gate for carrying a signature to another build. There is no shipped gameplay signature
  pack, and no `libminecraftpe.so` in the repo to name `sendToServer` for real.
- Emulator fixture: scan `fixture2.apk`, export full ZIP, check `LoopbackPacketSender` has 14 slots
  and base `PacketSender`; `LocalPlayer` has 5 slots and base `Player`.

## RoadLoader (32-bit companion engine for CaramelClient)

- Repo root `/workspace/project/RoadLoader`, branch `main`, HEAD `d80c9c7` (release candidate,
  M0–M6 landed). No JDK/Android SDK in this container; `rustup`/`cargo 1.100.1` and `cmake` (pip,
  `~/.local/bin`) were installed locally.
- Host gate: `scripts/run_host_tests.sh` (put `~/.local/bin` and `~/.cargo/bin` on `PATH`). It runs
  `cargo test --workspace` (142 tests), `cargo build --release` (builds
  `rust/target/release/libroad_core_32.so`), then CMake-builds `road_loader_32/tests` into
  `build/host-tests` and runs `road_host_tests` (101 cases). The C++ test binary links `-rdynamic`
  so `AllocatorOverride` tests intercept `operator new`.
- `road_loader_32` is ARM32/Thumb-2; host tests feed raw instruction words to `relocatePrologue`.
  Two masks are easy to get wrong: `bits[27:23] == 0b00010` is shared by TST/TEQ/CMP/CMN **and**
  MRS/MSR/BX/BLX/CLZ/BKPT, so it must also require `S == 0` before skipping; and 32-bit Thumb
  branches live in the `11110` space, not `11111` (the latter is LDR.W/STR.W). `encodeAbsoluteJump`
  no longer forces bit 0 on a Thumb destination; callers must tag Thumb targets themselves.
- `RoadStats` is **35 `jlong` fields**; keep `kStatsFields` in `JniBridge32.cpp` and
  `RoadConstants.STATS_LENGTH` in `road-loader-core` in sync.
- `road_host_fd` is a **borrowed** getter (`Region::fd()`); `road_host_dup_fd` returns an owned dup.
  `SharedRegion::duplicateFd()` must call `road_host_dup_fd`, never `road_host_fd`.
- Rust release profile sets `overflow-checks = true` and `panic = "abort"`: unchecked arithmetic in
  `extern "C"` functions aborts the whole process. Use `checked_*`/`saturating` conversions.
- `ASHMEM_SET_SIZE` is `_IOW('w', 3, size_t)`: `0x4004_7703` on 32-bit, `0x4008_7703` on 64-bit.
- Kotlin/JNI cannot be compiled here; changes were only brace-checked. Treat them as unverified.

## CaramelClient (Android launcher + SweetLoader preloader)

- Workspace root for this project: `/workspace/project/CaramelClient`. The SweetLoader native tree is
  a **git submodule/link** at `app/src/main/cpp/sweetloader` — check `git status` there separately.
- Verifiable gates in this container: `./gradlew :app:testDebugUnitTest` (~3,545 JVM tests) with
  `JAVA_HOME=/usr/lib/jvm/java-21-openjdk-amd64`, `ANDROID_HOME=/workspace/tools/sdk`, and
  `local.properties` pointing at that SDK. `assembleDebug` is NOT usable: no `cargo` here, so
  `:app:buildRustEngine` fails.
- There is **no ktlint/detekt in this project** (`:app:ktlintCheck` does not exist; that gate belongs
  to the Bedrock-Offsets repo).
- `FileSizeBudgetTest` enforces **per-file hard line-count budgets** and fails the test run when a
  file grows past its entry. Current tight ones: `MainActivity.java` 3,066, `VersionManager.java`
  1,490 (lowered 2026-12-03), `GamePackageManager.kt` 1,553. Any growth must be offset by deletions.
- APK manifest/versionCode reading lives in `core/minecraft/ApkBuildResolver` (Android-aware),
  which delegates the pure rules to `BuildVersionResolver`. `NativeLibraryVersionGate` owns
  `isPresent` / `presentGated` / `loadOrder(versionCode, File)`, so presence beats the version gate.
- `TranslationCoverageTest` requires every new user-visible string in all 10 locales; add the
  translations with the string, not later.
- `DeadCodeRemovalTest` and `Api28CompatTest` are behaviour gates: avoid `Stream.toList`,
  `List.getFirst/getLast`, and Java-17-only constructs.
- Instance (imported game) layout invariant, relied on by `MinecraftLauncher`, `AndroidLaunchProbe`
  and `GamePackageManager`: **`<versionDir>/base.apk.chimera`** plus
  **`<versionDir>/splits/*.apk.chimera`**. Anything left in `<versionDir>/apk/` is invisible at launch.
- Source packages do not follow directory paths in `launcher/core/versions` — several classes there
  declare `package org.chimeramc.client.core.versions;` while living under `.../launcher/core/versions/`.
  Match the neighbouring file's package, not the folder.
- Toolchain varies by container. In the 2026-12-01 audit container there was **no JDK and no Android
  SDK** (`which java` empty, `/usr/lib/jvm` missing), so the Gradle suite could not run; `g++ 14.2.0`
  and `make` were present. Always check `which java` before promising a Gradle run.
- **BerryAPI** (`/workspace/project/BerryAPI`) is a standalone C++ repo with a `Makefile`: `make test`
  builds the shared lib and every `tests/test_*.cpp`, runs `check-warnings`/`check-werror`, then all
  binaries (`== all tests passed ==`). This is the fast host gate for that repo.
- **SweetLoader** is Android-only (`CMakeLists.txt` errors when `NOT ANDROID`), and this container has
  no cmake/NDK. Verify edits with host `g++`: `g++ -std=c++20 -fsyntax-only -Wall -Wextra -Iinclude
  -Isrc -Ithird_party/imgui <file>`. `BerryApiJni.cpp` additionally needs a stub `jni.h` (minimal
  JNIEnv with FindClass/NewObjectArray/NewLongArray/SetLongArrayRegion/…) on `-I`; the real one is
  Android-only.
- More dir/package mismatches: `launcher/core/curseforge/CurseForgeBrowser.java` declares
  `package org.chimeramc.client.core.curseforge;`; `launcher/preloader/BerryApi.java` declares
  `package org.chimeramc.client.preloader;` (JNI symbols are
  `Java_org_chimeramc_client_preloader_BerryApi_*`). Match the file's own package line.
- `BerryApi.nativeGovernorStatus` contract is **17 longs** (6 quality floats + thermal + limited +
  platform + ceiling + rd chunks + max particles + entity dist + anim dist + cull_far_entities +
  lighting_updates_per_tick + target_fps); every float crosses as its raw bit pattern
  (`Float.intBitsToFloat`). `nativeCosmeticCatalog` returns `String[][]` (outer element class must be
  `[Ljava/lang/String;`, not `java/lang/String`).
- C++ syntax check without a full CMake configure: NDK clang at
  `$ANDROID_HOME/ndk/28.2.13676358/toolchains/llvm/prebuilt/linux-x86_64/bin/clang++`,
  `--target=aarch64-linux-android28 -std=c++20 -fsyntax-only -DFMT_HEADER_ONLY -Iinclude -Isrc
  -Ithird_party/imgui -I/tmp/fmt/include` (fmt comes from FetchContent, so clone fmt to /tmp first).
  `sweetloader_signature_rules_source.json` lives in the **app** at `resources/sweetloader/`.

## Release signing (BETA12 onward, 2026-12-02)

- BETA11's original key (`C=GB, O=Caramel, CN=Caramel Client`, SHA-256
  `C2:32:F5:…:7C:38`) was **never found** — not in the workspace, git history, user repos/gists/
  releases, repo secrets, or the `production` environment. BETA12 therefore uses a **new** key:
  - keystore `/workspace/keys/CaramelClient-release.jks`, alias `caramelclient`, RSA 4096,
    SHA256withRSA, valid to 2054-04-19.
  - cert SHA-256 `2B:63:2B:88:20:7F:07:8E:7A:EC:6B:E3:9D:A3:B0:82:CC:DA:EC:C7:3D:0D:AD:F4:2D:DD:F9:73:41:35:3B:B0`.
  - passwords + base64 + README in `/workspace/keys/`; also stored as repo Actions secrets
    `SIGNING_KEY_STORE`, `SIGNING_KEY_ALIAS`, `SIGNING_STORE_PASSWORD`, `SIGNING_KEY_PASSWORD`
    (CI's `Restore the release signing key` now succeeds).
  - **Never rotate it.** Any new key forces every user to uninstall (wipes worlds).
- BETA12 published as prerelease `BETA12` (tag → `d64c176c`, branch `release/beta12`) with
  `CaramelClient-BETA12-beta.apk` + `.sha256`.
- The `beta` build type no longer overrides `app_name`; default is `CaramelClient` everywhere.
- Build an APK with no local toolchain: dispatch `build.yml` on a branch; with the secrets set it
  uploads `CaramelClient-beta-apk`. `apksigner`/`zipalign` are in
  `/workspace/tools/android-build-tools/android-15/` (build-tools 35; JDK 21 from apt, reinstall
  after a container reset). Details in `2026-12-02.md`.

## Statica Phone skill (2026-12-04)

- Lives at `/workspace/project/.agents/skills/statica-phone/` (`SKILL.md`, `scripts/phone.sh`,
  `scripts/bootstrap.sh`, `references/`). Validates with the skill-creator `quick_validate.py`.
- SDK is installed at `/workspace/tools/android-sdk` (platform-tools, emulator, API 35
  `default` + `aosp_atd` x86_64, build-tools 35.0.0, platforms;android-35). AVDs:
  `statica-api35-default-x86_64` (works) and `statica-35` (ATD).
- **ATD images are visually blind here**: on `aosp_atd` API 35, `dumpsys gfxinfo` reports
  `Total frames rendered: 0` and `screencap` returns a uniform black PNG even with the activity
  resumed, on both `-gpu swiftshader_indirect` and `-gpu guest`. `default` renders normally.
- Boot times on this 4-vCPU/15 GB host without KVM: `default` ~7 min first cold boot, 2–5 min
  warm; `aosp_atd` ~2 min.
- Under TCG, system_server can ANR/crash during first boot (logcat `DeadSystemException`); wait
  for it to restart, set `hide_error_dialogs=1`, and broadcast `CLOSE_SYSTEM_DIALOGS`.
  `uiautomator dump` times out while the system is busy but works after it settles.
- Verified end-to-end: hello-world APK installs/launches/renders/screenshots; a deliberately
  crashing APK makes `phone.sh smoke` exit 1 with the `FATAL EXCEPTION` block.

## Statica Phone skill (`/workspace/Statica-phones-skill`, repo Lynxifyy/Statica-phones-skill)

- Rust CLI `src/` + bash fallback `scripts/phone.sh`; `scripts/statica` builds on first use.
- Black screenshots come from `hw.gpu.enabled = no` in the AVD config; rewrite to `yes` +
  `swiftshader_indirect`, and `up --wipe` if the AVD already booted GPU-disabled.
- No snapshots on overlayfs (`Length mismatch ... device 'ram'`); boot is 250–420 s under TCG.
- Measured vs bash: status −19%, launch −9%, shot −2%, ui ~0%; boot unchanged.
- Verify a device with `statica smoke` on fixtures from `tests/make-fixtures.sh`.

## Statica Phone (shareable skill) — /workspace/Statica-phones-skill

- Two front ends drive the same TCG Android emulator: Rust CLI (`scripts/statica`, src/) and a
  web control plane (`web/server.py`, `python3 server.py --port 12000`). Branch `rust-cli-and-gpu-fix`,
  PR #3 to main. Server seeds a phone+tablet registry in web/data/ (gitignored) from PROFILES.
- AVD `config.ini` MUST be `hw.gpu.enabled=yes`+`swiftshader_indirect` or the framebuffer is black.
- **Run at most ONE TCG guest at a time on a 4-vCPU host**; two crash system_server (package svc
  Broken pipe). Recover with `adb reboot`. TCG perf reality: cold boot 4-7min, screencap 5-12s,
  screenrecord ~1 frame/8s. Keep details in 2026-12-10.md.
- Browser automation (playwright MCP) here needs chrome at /opt/google/chrome/chrome + SUID sandbox
  copied into the browser dir (userns blocked) — details in 2026-12-10.md.
- GitHub user rule (2026-12-04): **every** commit on main AND gh-pages must be authored
  `Lynxifyy <Lynxifyy@proton.me>` — never agent/bot attribution. Both publish paths
  (`scripts/publish-pages.sh`, `.github/workflows/pages.yml`) now set that identity; rewrite history
  (filter-branch author filter) if it regresses. Heads: main `f5cee9a`, gh-pages `ff1e886`.
- `game res` / console RES (`wm size`) on this TCG host can trip the emulated Bluetooth stack into a
  native SIGABRT crash loop (`bt_stack_manage`) that needs `deactivate`+`up`; documented in README.
- Guard slow guest reads (`settings get`, `wm …`, `cmd wifi`) with toybox `timeout 15-20` or TCG
  stalls a step. Web console: auto-opens a running device, else shows setup/activate picker.

## Bedrock-Offsets (audit v3, 2026-12-15)

- Rust crate: `app/src/main/rust/offset_core`; tests `cargo test --lib` (379 pass).
  Android tests need `BEDROCK_ALLOW_MISSING_RUST=1` when no NDK Rust build is staged.
- `verify.rs` now has `Evidence` levels and `verify_against_named` (any symbol, not
  only `Java_*`). `slot_budget` ceiling is 2 GiB (was 512 MiB / 699k slots).
- `ClassRecord.senderCandidates` ranks `sendToServer` candidates from body facts
  (x1 pointer, vtable dispatch, callee); it is explicitly a candidate, never a name.
- **No `libminecraftpe.so` in the repo**: cannot verify a real `sendToServer` byte
  pattern or vtable index. Documented in `docs/PATTERN_PROVENANCE.md`; details in
  `2026-12-15.md`.

## RRS — Rust Recording Studio (2026-12-16)

- Repo `/workspace/project/RRS` → github.com/Lynxifyy/RRS. Workspace crates: `rrs-core`
  (engine), `rrs-cli` (`rrs`), `rrs-desktop` (`rrs-studio`, egui), `rrs-android-bridge` (JNI
  cdylib), plus `android/` Gradle app. 85 tests (`cargo test --workspace --release`).
- Phases = commits; all authored `Lynxifyy <Lynxifyy@proton.me>`, never co-authored.
  Released v1.0.0 with `RRS-1.0.0-android.apk`.
- **Emulator perf truth**: the Statica Pixel Tablet AVD (TCG, software GPU) is ~30-100x
  slower than native for the scalar compositor. Before caching, one 320x180 frame took 17 s
  (mostly ab_glyph rasterisation + full-image pattern passes). Fixes that mattered: static
  pattern cache per (w,h,label), bounding-box-limited sweep/marker passes, glyph bitmap cache
  keyed (face, size bits, char) with pen positions rounded to whole pixels.
- Android record path: `MediaCodec` input buffers can return <0 on the first frames — retry
  `dequeueInputBuffer` in a loop with `drain()` between attempts, else frames are dropped
  (9/10 at 320x180, 44/45 at 360p are typical on the emulator).
- Android 15 (targetSdk 35) forces edge-to-edge: the nav bar covers bottom controls unless
  `ViewCompat.setOnApplyWindowInsetsListener` pads the root view.
- Release signing: `assembleRelease` reads `RRS_KEYSTORE`, `RRS_KEYSTORE_PASSWORD`,
  `RRS_KEY_ALIAS`, `RRS_KEY_PASSWORD`; keystore at `/workspace/keys/rrs-release.jks`
  (alias `rrs`, RSA-4096, password in `/workspace/keys/rrs-release.pass`). Falls back to the
  debug key when unset. **Never rotate** — it changes the app identity for sideloaded users.
- `gh` needs `GH_TOKEN=$GITHUB_TOKEN`; plain `gh auth status` reports logged out.
- README JSON examples must match serde tagging: sources/items use `"kind"`, filters and
  transitions use `"type"` (externally tagged: `"kind": {"type": "fade"}`). Validate doc
  examples with `rrs scenes --collection`.

## RRS — Rust Recording Studio (`/workspace/project/RRS`, Lynxifyy/RRS)

- OBS clone in Rust: `rrs-core` (compositor, sources, filters, transitions, mixer, text),
  `rrs-cli`, `rrs-desktop` (egui/eframe, binary name `rrs-studio`), `android/` + `rrs-android-bridge`.
- **Every commit must be authored `Lynxifyy <Lynxifyy@proton.me>`, no co-author line.**
- Release key: `/workspace/keys/rrs-release.jks`, alias `rrs`, password in `rrs-release.pass`,
  cert `CN=RRS, O=Lynxifyy, C=US`, SHA-256 `DB:77:54:69:…:D9:9A`. Build with
  `RRS_KEYSTORE`/`RRS_KEYSTORE_PASSWORD`/`RRS_KEY_ALIAS=rrs` env vars; `apksigner` lives at
  `/workspace/tools/android-sdk/build-tools/35.0.0/`. 1.1.0 = versionCode 2, release `v1.1.0`
  ships `RRS-1.1.0.apk` + `.sha256`.
- Android app opens `demo::mobile_collection()` (960x540, frozen 640x360 capture providers);
  studio mode composites **both** preview and live scenes per frame (2x cost).
- Emulator (TCG, no KVM) is ~1000x slower: 480x270 composite ~9 s/frame (0.1 fps). Recording
  tests must use the `smoke 180p` preset (10 frames, ~2 min) — 720p·10s would take ~45 min.
- **Kill the Xvfb/llvmpipe desktop app before timing anything on the emulator**: it pegs all
  cores and stalls the guest (recording sat at "frame 0/10" for 100 s until it was killed).
- Desktop screenshots: `Xvfb :99 -screen 0 1600x940x24`, run with `LIBGL_ALWAYS_SOFTWARE=1`,
  capture with `ffmpeg -f x11grab -video_size 1600x940 -i :99 -frames:v 1 out.png`, drive with
  `xdotool mousemove X Y click 1`.
- `cargo test --workspace` = 91 tests (88 core + 3 bridge). The bridge tests render the
  `Main` scene of `mobile_collection()`, not the old `Studio` scene.
