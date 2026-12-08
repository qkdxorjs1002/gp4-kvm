# Build and verification

[Documentation](../README.md) · [한국어](#한국어)

Use Windows x64, Rust stable with the MSVC target, and Visual Studio Build Tools with the C++ toolset and Windows SDK. The preview uses Media Foundation and wgpu with the Direct3D 12 backend.

```powershell
rustup default stable-x86_64-pc-windows-msvc
cargo build --release --locked
cargo test --release --locked
cargo run --locked -- --list
cargo run --locked -- --probe '<device path>'
```

The binary is `target/release/gp4-kvm.exe`. The probe opens the selected capture device and reports the negotiated mode and first-frame time. Run this additional test suite on a machine with a DX12 adapter.

```powershell
cargo test --release --locked -- --include-ignored
```

The DX12 tests use synthetic frames to verify color, dimming and recovery, narrow layouts, and fullscreen touch controls. For verification with a real module, see the [hardware baseline](../hardware-baseline.md).

## 한국어

Windows x64에서 Rust stable MSVC와 Visual Studio Build Tools의 C++ 도구 및 Windows SDK를 사용합니다. 위 명령으로 빌드하면 `target/release/gp4-kvm.exe`가 생성됩니다.

- `--list`는 앱에서 선택할 수 있는 장치 이름과 경로를 표시합니다.
- `--probe`는 지정한 장치에서 협상 모드와 첫 프레임 시간을 측정합니다.
- DX12 환경에서 `--include-ignored`를 사용하면 테스트 영상의 색상, 수신 중단·복구, 좁은 창과 전체화면 터치 조작까지 검사합니다.

[릴리스 절차](releases.md#한국어) · [실기 기록](../hardware-baseline.md)
