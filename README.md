<h1 align="center">Pocket 4 KVM</h1>

<p align="center"><strong>View HDMI input from the GPD Pocket 4 KVM module on Windows.</strong></p>

<p align="center">
  <a href="https://github.com/qkdxorjs1002/gp4-kvm/releases/latest"><img src="https://img.shields.io/github/v/release/qkdxorjs1002/gp4-kvm" alt="Latest release" /></a>
  <img src="https://img.shields.io/badge/Windows-11%20x64-0078D4" alt="Windows 11 x64" />
</p>

<p align="center">
  <strong>English</strong> · <a href="README.ko.md">한국어</a> · <a href="docs/README.md">Documentation</a>
</p>

<p align="center">
  <img src="docs/assets/preview.png" width="960" alt="Pocket 4 KVM preview displaying a test signal" />
</p>

## Quick start

1. Run the Windows x64 setup and open **Pocket 4 KVM** from the Start menu. For portable use, extract the ZIP and run `gp4-kvm.exe`. [Latest release](https://github.com/qkdxorjs1002/gp4-kvm/releases/latest)
2. Connect the target's HDMI output to the module's HDMI input. Connect the USB data cable if you want to route the Pocket 4 keyboard and touchpad to the target.
3. In **연결** (Connection), select **HDMI Capture**. The app saves the selected device.

## What it does

- **HDMI preview** with fit, one-to-one pixel display, zoom, and fullscreen with touch-accessible controls.
- **Signal recovery** that dims the last frame while reconnecting and restores normal brightness when fresh video arrives.
- **Input status** that estimates target-side keyboard and mouse routing from the Pocket 4's local HID state.
- **Diagnostics** with the negotiated format, receive and render rates, and recent connection events.

The current build uses Korean interface labels. It requires Windows 11 x64 and a Direct3D 12 adapter. The Pocket 4 module was tested at 1920 × 1080, 60 fps. HDMI audio playback remains outside the current video build. See the [hardware notes](docs/hardware-baseline.md) for the measured modes and remaining tests.

## Build from source

```powershell
cargo build --locked --release
```

See the [build guide](docs/development/build.md) for Rust and Windows tooling, DX12 tests, and the device-probe command.

[Documentation](docs/README.md) · [Release process](docs/development/releases.md)
