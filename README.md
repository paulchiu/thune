# Thune

A small macOS menu bar app that synthesizes mechanical keyboard sounds as you type. The name is a portmanteau of "thocky tune".

There are no recorded audio files. Sounds are generated per key based on position and size, with slight pitch and gain variation on each press so it doesn't sound like a repeating loop.

<img src="docs/menu.png" alt="Thune menu" width="268">

## Install

Requires macOS 14.2 or later.

```bash
brew install --cask --no-quarantine paulchiu/tap/thune
```

Because Thune isn't notarized with an Apple developer certificate, macOS Gatekeeper will block it if you install without `--no-quarantine`. If that happens, either allow it under **System Settings > Privacy & Security > Open Anyway**, or strip the quarantine flag:

```bash
xattr -dr com.apple.quarantine /Applications/Thune.app
```

Thune also needs **Input Monitoring** permission in System Settings to hear key presses globally (macOS pauses event taps in password fields automatically, so passwords stay silent). Since builds are ad-hoc signed, you may need to re-enable Input Monitoring after an upgrade.

## Sound profiles

- Click
- Thocky (deep, full, crisp)
- Creamy
- Marbly

Quick samples with default settings:

Click

https://github.com/user-attachments/assets/5307d04e-9427-4a14-b1a0-fe915b552bee

Thocky full

https://github.com/user-attachments/assets/68c86ed2-0f1e-49f1-8203-b8a4c00c0e50

Creamy

https://github.com/user-attachments/assets/f4de2843-033d-4048-ad0a-d146bf19be57

Marbly

https://github.com/user-attachments/assets/b1b3ac91-aeb6-4940-b272-9adac4697c95

## How it works

Selecting a profile pre-generates key-down and key-up sounds for each key in RAM. A listen-only macOS event tap forwards key events over a lock-free ring buffer to a 128-frame Core Audio callback that mixes up to 32 voices. The audio stream pauses when you stop typing so idle CPU stays near zero.

It runs completely locally, only reads key-down, key-up, and modifier events, and never logs or translates what you type.

## Building from source

Requires macOS and a Rust toolchain.

```bash
./scripts/bundle.sh
open target/Thune.app
```

## License

MIT
