# Releases

[Documentation](../README.md) · [한국어](#한국어)

A numeric tag matching the package version identifies a release. The Windows workflow builds one x64 executable, packages it as a portable ZIP and an Inno Setup installer, verifies installation and removal, and publishes both packages and their SHA-256 checksums. [Package version](../../Cargo.toml)

| Asset | Contents |
| --- | --- |
| `gp4-kvm-<version>-windows-x64-setup.exe` | Installer for the current user with English and Korean dialogs, a Start menu shortcut, and an uninstall entry. |
| `gp4-kvm-<version>-windows-x64.zip` | The portable Windows executable, bilingual quick start, and third-party notices. |
| `SHA256SUMS.txt` | SHA-256 checksums for the installer and portable ZIP. |

```powershell
Get-FileHash .\gp4-kvm-0.1.1-windows-x64-setup.exe -Algorithm SHA256
```

After a local release build, run the packaging script with the path to the Inno Setup 6 compiler.

```powershell
.\scripts\Package-Release.ps1 -InstallerCompiler 'C:\Program Files (x86)\Inno Setup 6\ISCC.exe'
```

[Release workflow](../../.github/workflows/release.yml) · [GitHub Releases](https://github.com/qkdxorjs1002/gp4-kvm/releases)

## 한국어

`Cargo.toml`과 일치하는 숫자 태그를 푸시하면 Windows x64 빌드에서 같은 실행 파일로 설치 파일과 포터블 ZIP을 만듭니다. 자동화에서 설치와 제거를 검증한 뒤 배포 파일과 `SHA256SUMS.txt`를 게시합니다.

`-setup.exe`로 현재 사용자 계정에 설치하면 시작 메뉴에서 **Pocket 4 KVM**을 실행할 수 있습니다. 포터블 ZIP을 사용하려면 압축을 푼 뒤 `gp4-kvm.exe`를 실행합니다. Windows 11 x64와 Direct3D 12 어댑터가 필요합니다. [릴리스 목록](https://github.com/qkdxorjs1002/gp4-kvm/releases)
