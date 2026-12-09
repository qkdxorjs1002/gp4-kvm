[Setup]
AppId={{A43A6400-CEA6-4F27-8D95-D1F4BD367D7C}
AppName=Pocket 4 KVM
AppVersion={#AppVersion}
AppPublisher=Pocket 4 KVM
AppPublisherURL=https://github.com/qkdxorjs1002/gp4-kvm
AppUpdatesURL=https://github.com/qkdxorjs1002/gp4-kvm/releases/latest
DefaultDirName={localappdata}\Programs\Pocket 4 KVM
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
MinVersion=10.0.22000
ArchitecturesAllowed=x64os
ArchitecturesInstallIn64BitMode=x64os
UninstallDisplayIcon={app}\gp4-kvm.exe
OutputBaseFilename=gp4-kvm-{#AppVersion}-windows-x64-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "ko"; MessagesFile: "compiler:Languages\Korean.isl"

[Files]
Source: "{#PayloadDirectory}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs

[Icons]
Name: "{userprograms}\Pocket 4 KVM"; Filename: "{app}\gp4-kvm.exe"; WorkingDir: "{app}"
