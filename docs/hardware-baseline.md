# Pocket 4 KVM 실기 기록

초기 확인에서 Windows는 호스트를 `GPD G1628-04`로 보고했다. `pnputil /enum-devices /connected /class Camera`는 `Integrated Camera` 한 대를, `Image` 클래스는 빈 목록을 보고했다. 당시 케이블 및 모듈의 물리 상태는 미확인이다.

사용자는 이후 KVM 모듈이 장착된 상태라고 확인했다. 소프트웨어 테스트 후 `gp4-kvm --list` 결과는 빈 목록이었고, PnPUtil의 `Camera`와 `Image` 클래스에도 연결된 장치가 열거되지 않았다. 모듈의 영상 입력이 Windows에 나타나는 조건은 실기 시험에서 확인한다.

2026-12-08에 HDMI를 연결한 Pocket 4에서 Windows는 `HDMI Capture`(USB VID/PID `3188:1000`)와 `Integrated Camera`(`1E08:5520`)를 함께 감지했다. `gp4-kvm --probe`로 HDMI 장치만 열었다. 첫 프레임은 **663.1 ms**에 수신했고, 장치는 **1920 × 1080, 60 fps, YUY2**로 협상했다. Media Foundation 출력은 같은 해상도와 프레임율의 **RGB32**였다. 대상 장비의 송출 모드는 별도로 측정하지 않았다.

실행을 재개했을 때 Windows는 HDMI 캡처 장치를 `Disconnected`로 보고했다. 내장 카메라가 Windows 장치 목록에 있는 상태에서 새 릴리스의 앱 메뉴와 `--list`에서는 내장 카메라가 제외된 것을 확인했다.

사용자가 HDMI를 다시 연결한 뒤 최신 앱에서 `HDMI Capture`를 선택했다. 장치 메뉴에는 내장 카메라가 표시되지 않았다. 약 7.7초 동안 세 차례 확인한 앱 상태는 모두 **HDMI 수신 중**이었다. 1920 × 1080, 60 fps의 협상 모드에서 실제 수신은 **59.6~60.2 fps**, DX12 렌더링은 **59.6~60.6 fps**였다. 앱이 보고한 덮어쓴 프레임은 **0개**였다.

### HDMI 색상 확인

기준 RGB32 패턴에서 회색 채널 값 16이 미리보기에서는 71로 표시되는 감마 오류를 재현했다. 캡처 텍스처를 sRGB로 처리하도록 수정한 뒤, 검정·흰색·중간 회색·RGB 원색 등을 포함한 기준 색상 9개가 맞춤 및 1:1 보기의 DX12 출력에서 모두 원래 값과 일치했다.

대상 기기에 1920 × 1080 RGB 기준 이미지를 전체화면으로 띄운 뒤 HDMI를 통해 캡처한 프레임 하나를 앱의 DX12 미리보기에도 그려 비교했다. 확인한 16개 패치 모두 캡처의 RGB32 값과 DX12 출력 값이 같았다. 원본 이미지와 캡처 사이에는 아래와 같은 차이가 남았다.

| 대상의 기준 RGB | Media Foundation RGB32 | 앱 DX12 출력 |
|---|---|---|
| `#000000` | `#000000` | `#000000` |
| `#00FF00` | `#21FB38` | `#21FB38` |
| `#808080` | `#737373` | `#737373` |
| `#FFFF00` | `#FCFF40` | `#FCFF40` |
| `#FFFFFF` | `#FFFFFF` | `#FFFFFF` |

남은 차이는 앱이 DX12로 그리기 전 RGB32 프레임에서 이미 관측됐다. 대상의 HDMI 출력, 모듈, Media Foundation 포맷 변환 중 어느 단계에서 발생하는지는 별도로 구분하지 않았다.

[GPD 공식 다운로드](https://www.gpd.hk/gpdpocket4firmware)는 HDMI IN Tool V2.1.9와 OBS를 안내한다. [공급사 자료의 다운로드 링크](https://wiki.droix.store/sources/gpd-pocket-4-supplier-resources)를 통해 받은 RAR을 Windows에서 설치 없이 읽었다.

| 파일 | 관찰 | SHA-256 |
|---|---|---|
| 다운로드 RAR | `GPD HDMI IN v2.1.9 Setup.msi` 포함 | `7103ce800d3d58037a660be099eaad9a71cabb2a694be989f85fab1ce8839cb5` |
| `GPD HDMI IN v2.1.9 Setup.msi` | `Property` 표에 제조사 GPD, 제품 버전 2.1.9. Authenticode `NotSigned` | `a61576ff33e3f44c9ef9aa9bea6b8e39d208c909a61648d85992f9f2d2ee123c` |
| `HDMI IN.exe` | 동일 해시의 사본 두 개, 파일 버전 2.1.8.0, 네이티브 x86 PE, Authenticode `NotSigned` | `8b636d6ff8fb25740d4e60900f2208d5558a39a9686f5c0a53e8f1cc6d372309` |

| 기능 | 실제 관찰과 근거 위치 | 추론 및 미확인 사항 | 제품 결정 |
|---|---|---|---|
| 영상 | `objdump -p`로 `HDMI IN.exe`의 OpenCV HighGUI 2.4.9 `cv::VideoCapture` import를 확인했다. | 사용하는 캡처 백엔드, 장치 선택 및 협상 포맷은 미확인이다. | 표준 Media Foundation 경로로 PoC를 진행하고 실측 차이를 비교한다. |
| 오디오 | 실행 파일의 `WINMM.dll` import에 `waveInOpen`, `waveInStart`, `waveOutOpen`, `waveOutWrite`가 있다. | 일반 Windows 입력과 출력 스트림을 쓰는 경로가 있다. HDMI에 대응하는 오디오 엔드포인트는 미확인이다. | 실기에서 엔드포인트가 확인되면 WASAPI 재생을 검증한다. |
| 입력 | 사용자가 모듈 USB 케이블 연결·분리로 로컬과 대상 입력이 전환되는 것을 실기에서 확인했다. Pocket 4에서 해당 키보드·마우스 장치 쌍의 해제와 복귀를 확인했다. | 대상 장비의 입력 수신 상태와 Windows에서 전환을 요청할 수 있는지는 미확인이다. | 앱은 로컬 연결 상태에서 대상 기기의 연결을 추정해 아이콘으로 표시하고 USB 케이블 전환을 안내한다. |

공식 앱 정적 조사의 근거는 Windows Installer 데이터베이스와 PE import다. [REA 네이티브 분석](https://github.com/morluto/rea/blob/main/.agents/skills/reverse-engineer-anything/SKILL.md)은 비교에서 남는 동작을 추적할 때 사용한다.

## 케이블별 기록

공식 앱과 OBS를 종료한 뒤 각 배선 상태에서 명령을 실행한다. 대상도 Windows라면 대상에서 `-Computer Target`으로 반복한다. 다른 운영체제라면 해당 OS의 장치 목록을 기록한다. 공식 패키지를 확보하면 `-OfficialPackage`로 원본이나 추출한 실행 파일을 지정해 해시와 서명 상태를 남긴다.

```powershell
powershell.exe -NoProfile -ExecutionPolicy RemoteSigned -File .\scripts\Collect-Baseline.ps1 -Connection HdmiOnly -Computer Pocket4
```

| 상태 인수 | 장치 목록 | 내장 키보드 | 내장 터치패드 | 로컬 터치 | 외장 마우스 | USB 분리 후 복귀 |
|---|---|---|---|---|---|---|
| `Disconnected` | 미측정 | — | — | — | — | — |
| `HdmiOnly` | 미측정 | — | — | — | — | — |
| `UsbOnly` | 미측정 | — | — | — | — | — |
| `HdmiAndUsb` | 미측정 | — | — | — | — | — |

외장 마우스는 연결 위치까지, 각 입력은 Pocket 4 또는 대상 중 어느 쪽에서 관찰했는지 기록한다. `.lab`의 장치 목록을 공유할 때는 장치 인스턴스의 고유 식별자를 가린다.

### Pocket 4의 로컬 입력 장치 감지

2026-12-08에 모듈 USB 케이블을 연결하기 전 Windows PnP 목록에 키보드와 마우스가 각각 한 대씩 있었다. 연결 후 두 장치가 동시에 `Disconnected`로 바뀌었다. 키보드는 `HID\VID_258A&PID_000C&MI_00`, 마우스는 같은 VID/PID의 `MI_01&Col01`이었다. 두 장치의 Windows 제거 시각도 같았다. 연결 상태에서 Raw Input의 키보드·마우스 목록은 각각 0대였고, HDMI 캡처 장치는 Windows에 계속 등록되어 있었다.

케이블을 분리한 뒤에는 같은 두 장치가 PnP에서 `Started`로 돌아왔고, 두 장치의 Windows 도착 시각이 같았다. Raw Input에서도 키보드와 마우스가 각각 한 대씩 다시 나타났다. 이 장치 쌍으로 Pocket 4의 로컬 입력 해제와 복귀를 감지할 수 있다. 대상 장비가 실제 키·포인터 입력을 받는지는 대상 쪽 시험이 필요하다.

## 앱 비교

| 앱 | HDMI 출력 모드 | Windows 협상 모드 | 첫 화면 | HDMI 오디오 | 재부팅·재연결 및 종료 |
|---|---|---|---|---|---|
| GPD HDMI IN Tool | — | — | — | — | — |
| OBS | — | — | — | — | — |
| Rust 미리보기 | 미측정 | 1920 × 1080, 60 fps, YUY2 → RGB32 | 첫 프레임 663.1 ms, DX12 렌더링 59.6~60.6 fps | — | — |

차이가 있으면 기능, 재현 조건, 실제 관찰, 근거 위치, 추론, 미확인 사항, 제품 결정을 기록한다. 장치와 영상 소스가 준비되면 `PLAN.md` §7의 횟수와 시간 기준으로 측정한다.
