# Phones: iOS and Android (experimental)

EXPERIMENTAL: these targets may change in any 1.x release.

```
fledge build --target aarch64-apple-ios file.fdg       # an iPhone or iPad
fledge build --target aarch64-apple-ios-sim file.fdg   # the iOS simulator on an Apple silicon Mac
fledge build --target x86_64-apple-ios-sim file.fdg    # the iOS simulator on an Intel Mac
fledge build --target aarch64-linux-android file.fdg   # Android phones (arm64-v8a)
fledge build --target x86_64-linux-android file.fdg    # the Android emulator (x86_64)
```

Each compiles the C of `build --release` for the target at -O3. `-o` names the output, `--emit-c C` keeps the C.
iOS needs Xcode (the clang and SDKs of `xcrun`); the lowest iOS is 13.0, or `IPHONEOS_DEPLOYMENT_TARGET`.
Android needs the NDK: `ANDROID_NDK_HOME`, or the newest NDK in the SDK (`ANDROID_HOME`, `~/Library/Android/sdk`).
The Android API level is 24 (Android 7.0); give another after the name: `aarch64-linux-android28`.
`ios` and `android` name all their targets at once, for libraries.

A program runs in the simulator (`xcrun simctl spawn booted ./file`) or with adb
(`adb push file /data/local/tmp/ && adb shell /data/local/tmp/file`). An app uses a library instead.

## What differs

- `link "name"` takes the library from the SDK or NDK of the target (`sqlite3` and `z` are in the iOS SDK,
  `z` in the NDK); a C file of `link` is compiled for the target.
- `use http`: servers work; requests need libcurl, which phones lack, and fail with an error.
- `use window`: drawing and offscreen windows work; windows on the screen need SDL, so an app shows its own.
- `use process` needs Android API 28 (posix_spawn). iOS apps may not start processes.
- Android libraries are linked for 16 KB pages, which Google Play asks of new apps.

## Not supported

FDG0017 names what a program needs that the target lacks: the modules `audio` and `image` (their vendored
C libraries are built only for this machine) and `process` below Android API 28.

tests/mobile.sh builds files of tests/ok for every target this machine has tools for, and runs them in a
booted iOS simulator (`FLEDGE_SIM=booted`) and on a device or emulator that `adb` sees.
