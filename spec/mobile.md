# Phones: iOS and Android

Experimental in 1.0: may change in a 1.x release (`fledge spec stability`).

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

## Libraries for apps

An app calls Fledge through `@export fn`s (spec/export.md) of a library:

```
fledge build --target ios --lib static geo.fdg       # geo.xcframework: device, and arm64 + x86_64 simulators
fledge build --target android --lib shared --jni com.example.Geo geo.fdg   # the folder geo-android
fledge build --target wasm32-browser --lib shared geo.fdg   # geo.wasm, geo.mjs and geo.h
```

- iOS: the xcframework holds a static library per platform and `Headers/` with `geo.h` and a `module.modulemap`,
  so Swift says `import geo`. Add it to the Xcode project. iOS libraries are static only.
- Android: `geo-android/jniLibs/arm64-v8a/libgeo.so` and `x86_64/` (Gradle takes `jniLibs` as it is),
  `include/geo.h` for your own C or C++, and with `--jni` the JNI functions inside the library and
  `java/com/example/Geo.java`: `Geo.add(2, 3)` from Java or Kotlin. `--lib static` gives `.a` files instead.
- Web: `import { load } from "./geo.mjs"; const geo = await load(); geo.add(2, 3)`.
- One target (`--target aarch64-linux-android`) gives one library and its header, as `--lib` does here.
- `-o` names the xcframework, the folder or the file.

JNI and JavaScript get the functions whose types are numbers, bool, enums without values, `str` and arrays of
numbers: `str` is `String`, `[f32]` is `float[]` (Java) or `Float32Array` (JS; `[long]` is `BigInt64Array`), and
the items come back changed. Java has no unsigned types: `u64` is `long`. In JS `long` and `u64` are BigInt.
Other functions (structs, function values, `T?` and `T!` results) are listed in a comment; call them from C or
C++ through the header. `error()` gives the error of the last call, as `geo_error()` does.

## What differs

- `link "name"` takes the library from the SDK or NDK of the target (`sqlite3` and `z` are in the iOS SDK,
  `z` in the NDK); a C file of `link` is compiled for the target.
- `use http`: servers work; requests need libcurl, which phones lack, and fail with an error.
- `use window`: drawing and offscreen windows work; windows on the screen need SDL, so an app shows its own.
- Android has no /tmp: an app writes below its own folder (`getFilesDir()`), which it passes to Fledge.
- `use process` needs Android API 28 (posix_spawn). iOS apps may not start processes.
- Android libraries are linked for 16 KB pages, which Google Play asks of new apps.

## Not supported

FDG0017 names what a program needs that the target lacks: the modules `audio` and `image` (their vendored
C libraries are built only for this machine) and `process` below Android API 28.

tests/mobile.sh builds files of tests/ok for every target this machine has tools for, and runs them in a
booted iOS simulator (`FLEDGE_SIM=booted`) and with `FLEDGE_ADB=1` on a device or emulator that `adb` sees.
tests/mobile_lib.sh builds the three kinds of library and calls each from a C host (in the simulator, with adb)
and from node.
