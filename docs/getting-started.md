# Quick start

[Documentation](https://github.com/qkdxorjs1002/gp4-kvm/tree/main/docs) · [한국어](#한국어)

## Download and connect

1. On Windows 11 x64, run the `-setup.exe` download to install for the current user. For portable use, extract the ZIP. [Latest release](https://github.com/qkdxorjs1002/gp4-kvm/releases/latest)
2. Connect the target's HDMI output to the KVM module's HDMI input. For keyboard and touchpad routing, also connect a USB data cable between the target and the module's USB port.
3. Open **Pocket 4 KVM** from the Start menu or run `gp4-kvm.exe` from the extracted ZIP. Open **연결** (Connection) and select **HDMI Capture**. The built-in webcam is filtered out.

To remove the installed copy, open **Settings → Apps → Installed apps** and select **Pocket 4 KVM → Uninstall**.

## Use the preview

| Control | Action |
| --- | --- |
| **맞춤**, **1:1**, **확대** | Fit the image, show one capture pixel per display pixel, or zoom. Drag a larger image to pan. |
| **전체화면** | Enter fullscreen. Touch **도구 표시** and then **전체화면 해제** to leave, or press `Esc` with a local keyboard. |
| **빠른 명령** | Search for a command. The keyboard shortcut is `Ctrl+Shift+P`. |
| **연결** | Select the capture device and format. Use the refresh icon beside the device list to rescan. |
| **진단** | See and copy capture mode, frame rates, dropped frames, and recent errors. |

The keyboard and mouse indicators use the target device's perspective. A filled dot indicates estimated target-side routing, a dash indicates no target-side connection, and a hollow circle indicates unknown. The estimate comes from the Pocket 4's local devices. Details are under **연결 → USB 입력**.

## Troubleshooting

| Symptom | Check |
| --- | --- |
| No HDMI Capture device | Check that the module is seated and the target is sending HDMI. Refresh the device list. |
| Device is busy | Close other capture applications, then use **다시 시도** in Connection. |
| Windows denies access | Use the camera settings link in Connection to check desktop-app camera access. |
| Preview is dimmed | The app is showing the last frame while it reconnects. Fresh video restores full brightness. |

## 한국어

### 설치와 연결

1. Windows 11 x64에서 `-setup.exe` 파일을 실행해 현재 사용자 계정에 설치합니다. 포터블로 사용하려면 ZIP을 풉니다. [최신 릴리스](https://github.com/qkdxorjs1002/gp4-kvm/releases/latest)
2. 대상 기기의 HDMI OUT을 모듈의 HDMI IN에 연결합니다. 키보드와 터치패드를 대상에서 쓰려면 모듈의 USB 포트와 대상 기기를 데이터 케이블로 연결합니다.
3. 시작 메뉴에서 **Pocket 4 KVM**을 열거나 압축을 푼 곳에서 `gp4-kvm.exe`를 실행합니다. **연결** 탭에서 **HDMI Capture**를 선택합니다. 내장 웹캠은 목록에서 제외됩니다.

앱을 제거하려면 **설정 → 앱 → 설치된 앱**에서 **Pocket 4 KVM → 제거**를 선택합니다.

### 화면 조작

| 조작 | 설명 |
| --- | --- |
| **맞춤**, **1:1**, **확대** | 비율에 맞춰 표시하거나 원본 픽셀 크기로 표시하거나 확대합니다. 화면이 창보다 크면 드래그해 이동합니다. |
| **전체화면** | 전체화면에 진입합니다. 오른쪽 위의 **도구 표시 → 전체화면 해제**를 터치하거나 로컬 키보드에서 `Esc`를 누릅니다. |
| **빠른 명령** | 실행할 명령을 검색합니다. 단축키는 `Ctrl+Shift+P`입니다. |
| **연결** | 영상 장치와 포맷을 선택합니다. 장치 목록 오른쪽의 아이콘으로 새로고침합니다. |
| **진단** | 캡처 모드, FPS, 덮어쓴 프레임과 최근 오류를 확인하고 복사합니다. |

하단의 키보드·마우스 표시기는 대상 기기 기준입니다. 채워진 점은 대상 연결 추정, 짧은 선은 대상 연결 해제, 빈 원은 확인 불가입니다. Pocket 4의 로컬 장치 상태를 바탕으로 추정하며, **연결 → USB 입력**에서 상세 상태를 볼 수 있습니다.

### 문제 해결

| 증상 | 확인 방법 |
| --- | --- |
| HDMI Capture가 목록에 없음 | 모듈 장착과 대상의 HDMI 출력을 확인하고 장치 목록을 새로고침합니다. |
| 장치 사용 중 | 다른 캡처 앱을 닫고 **연결 → 다시 시도**를 누릅니다. |
| 카메라 접근 필요 | **연결**의 Windows 카메라 설정 링크에서 데스크톱 앱의 권한을 확인합니다. |
| 미리보기가 어두움 | 재연결 중 마지막 프레임을 표시하고 있습니다. 새 영상이 오면 원래 밝기로 돌아옵니다. |
