<h1 align="center">Pocket 4 KVM</h1>

<p align="center"><strong>Windows에서 GPD Pocket 4 KVM 모듈의 HDMI 입력을 봅니다.</strong></p>

<p align="center">
  <a href="https://github.com/qkdxorjs1002/gp4-kvm/releases/latest"><img src="https://img.shields.io/github/v/release/qkdxorjs1002/gp4-kvm" alt="최신 릴리스" /></a>
  <img src="https://img.shields.io/badge/Windows-11%20x64-0078D4" alt="Windows 11 x64" />
</p>

<p align="center">
  <a href="README.md">English</a> · <strong>한국어</strong> · <a href="docs/README.ko.md">문서</a>
</p>

<p align="center">
  <img src="docs/assets/preview.png" width="960" alt="테스트 신호를 표시하는 Pocket 4 KVM 미리보기" />
</p>

## 빠른 시작

1. Windows x64 설치 파일을 실행하고 시작 메뉴에서 **Pocket 4 KVM**을 엽니다. 포터블로 사용하려면 ZIP을 풀고 `gp4-kvm.exe`를 실행합니다. [최신 릴리스](https://github.com/qkdxorjs1002/gp4-kvm/releases/latest)
2. 대상 기기의 HDMI 출력을 모듈의 HDMI 입력에 연결합니다. Pocket 4 키보드와 터치패드를 대상에서 쓰려면 USB 데이터 케이블도 연결합니다.
3. 왼쪽 **연결**에서 **HDMI Capture**를 선택합니다. 앱은 마지막으로 선택한 장치를 저장합니다.

## 주요 기능

- **HDMI 미리보기**에서 화면 맞춤, 1:1 픽셀, 확대, 터치로 조작할 수 있는 전체화면을 제공합니다.
- **재연결** 중에는 마지막 화면을 어둡게 표시하고, 새 영상이 들어오면 원래 밝기로 돌아옵니다.
- **입력 상태**는 Pocket 4에서 확인한 내장 HID 장치 상태로 대상 연결을 추정합니다.
- **진단**에서 협상 포맷, 수신·렌더링 FPS, 최근 연결 기록을 확인합니다.

Windows 11 x64와 Direct3D 12 어댑터가 필요합니다. Pocket 4 모듈에서 1920 × 1080, 60fps 수신을 확인했습니다. 현재는 영상 미리보기 빌드이며, HDMI 오디오 재생은 개발 계획에 남아 있습니다. [실기 기록](docs/hardware-baseline.md)에서 측정 결과와 남은 시험을 확인할 수 있습니다.

## 소스에서 빌드

```powershell
cargo build --locked --release
```

필요한 Rust·Windows 도구, DX12 테스트, 장치 진단 명령은 [빌드 안내](docs/development/build.md)에 정리했습니다.

[문서 목차](docs/README.ko.md) · [배포 절차](docs/development/releases.md)
