# Releases

[Documentation](../README.md) · [한국어](#한국어)

A numeric tag matching the package version in [Cargo.toml](../../Cargo.toml) identifies a release. The Windows workflow runs tests, builds the x64 executable, packages the portable ZIP, and publishes it with its SHA-256 checksum. Package and release versions come from the tagged source.

| Asset | Contents |
| --- | --- |
| `gp4-kvm-<version>-windows-x64.zip` | The portable Windows executable, bilingual quick start, and third-party notices. |
| `SHA256SUMS.txt` | SHA-256 checksum of the downloadable ZIP. |

```powershell
Get-FileHash .\gp4-kvm-0.1.0-windows-x64.zip -Algorithm SHA256
```

The tag-triggered workflow is [release.yml](../../.github/workflows/release.yml). For the published files, see [GitHub Releases](https://github.com/qkdxorjs1002/gp4-kvm/releases).

## 한국어

`Cargo.toml`과 일치하는 숫자 태그를 푸시하면 Windows x64 빌드, 테스트, ZIP 패키징과 릴리스 게시가 순서대로 실행됩니다. `SHA256SUMS.txt`에서 다운로드한 ZIP의 SHA-256을 확인할 수 있습니다.

배포 ZIP을 푼 뒤 `gp4-kvm.exe`를 실행합니다. Windows 11 x64와 Direct3D 12 어댑터가 필요합니다. [릴리스 목록](https://github.com/qkdxorjs1002/gp4-kvm/releases)
