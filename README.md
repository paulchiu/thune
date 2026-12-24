# Thune

A small macOS menu bar app that plays synthesized mechanical keyboard sounds while you type. The name is a portmanteau of "thocky tune".

No recorded audio files. Each key has its own sound based on its position and size on the keyboard, with a bit of variation on each press so it doesn't sound like the same clip looping over and over.

## Sound profiles

- Click (baseline)
- Thocky (deep, full, crisp)
- Creamy
- Marbly

## How it works

When you pick a profile, Thune generates the key-down and key-up sounds for each key and caches them in RAM. On each key press, a listen-only macOS event tap pushes the key event over a lock-free ring buffer to a 128-frame Core Audio callback, mixing up to 32 overlapping voices with slight pitch and gain variation. When you stop typing, the audio stream pauses so it sits near zero CPU.

Everything runs locally. It only looks at key-down, key-up, and modifier events to pick a sound, and never translates or logs what you type.

## Permissions

Thune needs **Input Monitoring** permission in macOS System Settings to hear key presses globally. macOS automatically pauses event taps in password fields, so typing passwords stays silent.

## Building from source

Requires macOS and a Rust toolchain.

```bash
./scripts/bundle.sh
open target/Thune.app
```

## License

MIT
