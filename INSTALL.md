# Install

All packages are on the [releases page](https://github.com/ericcurtin/paceborne/releases). Each one comes with `SHA256SUMS`, so that you can check the download.

## Android 9 or newer

1. On the phone open the newest release and touch the file that ends in `android-aarch64.apk`.
2. Open the downloaded file. Android asks once whether your browser may install apps. Allow it, go back, and touch **Install**.
3. Play Protect may say that it does not know the app. Touch **More details** and **Install anyway**.

The package is signed with the project's own key. It does not come from the Play Store, so updates do not arrive by themselves: install the newer file over the old one. Your data stays.

### Before the first long run

Some phones, above all from Xiaomi, Redmi, POCO, Huawei, Honor, Oppo, Vivo and Samsung, stop apps when the screen is off. In Paceborne open **Settings**, then **Keep recording**. It names the settings of your phone and opens them.

### A tracker, watch or scale

In Paceborne open **Settings**, then **Trackers and Health Connect**. The page shows the steps and opens the app of the maker. The app of the maker stays installed, because only it can fetch the data from the tracker. [docs/DEVICES.md](docs/DEVICES.md) says what each device can send.

### A watch with Wear OS 3 or newer

The small watch app sends the heart rate of the watch to the phone during a recording. It shows the time, the distance and the pace, has the buttons to start, pause and finish, and vibrates in a chase. It works with the Android app and needs no account.

1. A watch cannot open a downloaded file, so a computer has to help. Install the [platform tools](https://developer.android.com/tools/releases/platform-tools) of Android on it.
2. On the watch open **Settings**, **About watch**, **Versions**, and touch **Build number** seven times. Then under **Developer options** switch on **ADB debugging** and **Wireless debugging**, and choose **Pair new device**. The watch shows an address and a code. The names differ a little from watch to watch.
3. On the computer: `adb pair ADDRESS CODE`, then `adb connect ADDRESS` with the address on the page **Wireless debugging**, then `adb install paceborne-VERSION-wear-os.apk`.
4. Open Paceborne on the watch and allow what it asks for. In Paceborne on the phone touch the start button in the middle, then **Add a heart-rate sensor**, and choose the watch. Phone and watch ask once whether they may pair. Say yes on both.
5. Switch the debugging on the watch off again.

## macOS 12 or newer, Apple silicon

1. Open the `.dmg` file and drag Paceborne to **Applications**.
2. Open it. macOS says that it cannot check the app. Close the message.
3. Open **System Settings**, **Privacy & Security**, scroll down and choose **Open Anyway**. This is needed once for each version.

The app is not notarised, because that needs a paid Apple account. It has only a local signature, which says nothing about who made it. `SHA256SUMS` tells whether your download is the file of this project.

## Windows 10 or 11

1. Open the file that ends in `windows-x86_64-setup.exe`. For a computer with an ARM processor take `windows-aarch64-setup.exe`.
2. SmartScreen warns about an unknown publisher. Choose **More info**, then **Run anyway**.

It installs for your user only and needs no administrator. Remove it under **Settings**, **Apps**. Your data stays unless you delete it. The file is not signed with a certificate. Paceborne shows its pages with Microsoft Edge WebView2, which Windows 11 and an updated Windows 10 have.

## Linux

You need a system from 2022 or newer (glibc 2.35) with WebKitGTK 4.1.

- **Debian, Ubuntu and others**: `sudo apt install ./paceborne_VERSION_amd64.deb`, or `arm64` for ARM. It brings in what it needs.
- **Any other**: make the AppImage executable and start it: `chmod +x Paceborne-*.AppImage`. It uses the WebKitGTK of your system. If it is missing, install `webkit2gtk4.1` (Fedora), `webkit2gtk-4.1` (Arch) or `libwebkit2gtk-4_1-0` (openSUSE).

## iPhone and iPad with iOS 15 or newer

Apple lets nobody install an app outside its store without a signature, and this project has no paid Apple account. So the `.ipa` file is **not signed** and cannot be opened on the phone directly. With a free Apple account and a computer you can sign it yourself with a sideloading tool. Such a signature ends after 7 days and has to be renewed, and some abilities may be refused. Apple Health works only if the signing tool gives the app the HealthKit right.

On the iPhone, the emergency card for the locked phone is not there: iOS has its own, in the Health app.

The file with `ios-with-watch` in its name also holds the small app for an Apple Watch. It needs a tool that signs watch apps too, such as Xcode with a paid account. If your tool stops with an error, take the other file.

The file `ios-simulator-aarch64.zip` is for developers: unpack it and run `xcrun simctl install booted Paceborne.app`.

## Build it yourself

You need Rust, a JDK 17 or newer, and the Android SDK with its NDK.

```
export ANDROID_HOME=/path/to/android-sdk
cargo xtask package android
```

The package is written to `dist/`. Without the project's key it gets a throwaway key, so it cannot replace an installed release.
The other targets are `linux`, `windows`, `macos`, `ios` and `ios-sim`; each is built on its own system.
On Linux, `cargo run -p paceborne-app -- --sample` starts the app with made-up data.
