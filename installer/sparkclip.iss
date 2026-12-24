; SparkClip Windows 11 Installer (Inno Setup 6)
; Compiles cleanly on GitHub Actions windows-latest (`iscc /DAppVersion=0.1.0 installer/sparkclip.iss`).

#ifndef AppVersion
  #define AppVersion "0.1.4"
#endif

#define AppName "SparkClip"
#define AppPublisher "SparkClip Contributors"
#define AppURL "https://github.com/rostikowb/sparkclip"
#define AppExeName "sparkclip.exe"

[Setup]
AppId={{8D6B4F7A-9C1E-42B1-9F60-4C6B7E52A8D1}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher={#AppPublisher}
AppPublisherURL={#AppURL}
AppSupportURL={#AppURL}/issues
AppUpdatesURL={#AppURL}/releases
DefaultDirName={localappdata}\Programs\SparkClip
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
LicenseFile=..\LICENSE
OutputDir=..\dist
OutputBaseFilename=SparkClip-Setup-v{#AppVersion}
SetupIconFile=..\assets\sparkclip.ico
UninstallDisplayIcon={app}\{#AppExeName}
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
CloseApplications=force
RestartApplications=yes
ShowLanguageDialog=auto
UsePreviousAppDir=yes
UsePreviousTasks=yes
UsePreviousLanguage=yes

[Languages]
; English MUST be first so it is the default installer language
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "ukrainian"; MessagesFile: "compiler:Languages\Ukrainian.isl"
Name: "chinesesimplified"; MessagesFile: "languages\ChineseSimplified.isl"

[CustomMessages]
english.AutoStart=Start SparkClip automatically with Windows (recommended)
ukrainian.AutoStart=Запускати SparkClip разом із Windows (рекомендовано)
chinesesimplified.AutoStart=随 Windows 启动自动运行 SparkClip（推荐）
english.ElevatedMode=Work in Administrator windows (intercept Win+V over Task Manager / Admin apps — asks UAC once)
ukrainian.ElevatedMode=Працювати у вікнах Адміністратора (Win+V поверх Argus / Task Manager — разовий запит UAC)
chinesesimplified.ElevatedMode=在管理员窗口中生效（可在任务管理器/管理员应用中拦截 Win+V — 仅需一次 UAC 授权）
english.DisableWinClip=Disable built-in Windows Win+V history (saves up to hundreds of MB of RAM)
ukrainian.DisableWinClip=Вимкнути вбудовану історію Windows Win+V (економить до сотень МБ RAM)
chinesesimplified.DisableWinClip=禁用 Windows 内置 Win+V 剪贴板历史（可节省高达数百 MB 内存）
english.StartMenuIcon=Create a Start Menu shortcut
ukrainian.StartMenuIcon=Створити ярлик у меню «Пуск»
chinesesimplified.StartMenuIcon=创建「开始」菜单快捷方式
english.DesktopIcon=Create a Desktop shortcut
ukrainian.DesktopIcon=Створити ярлик на робочому столі
chinesesimplified.DesktopIcon=创建桌面快捷方式
english.LaunchAfter=Launch SparkClip now
ukrainian.LaunchAfter=Запустити SparkClip зараз
chinesesimplified.LaunchAfter=立即启动 SparkClip
english.DeleteUserData=Do you also want to remove your saved clipboard history and settings?
ukrainian.DeleteUserData=Видалити також збережену історію буфера та налаштування?
chinesesimplified.DeleteUserData=是否同时删除已保存的剪贴板历史记录和设置？

[Tasks]
Name: "autostart"; Description: "{cm:AutoStart}"; GroupDescription: "{cm:AdditionalIcons}"
Name: "disablewinclip"; Description: "{cm:DisableWinClip}"; GroupDescription: "{cm:AdditionalIcons}"
Name: "elevatedmode"; Description: "{cm:ElevatedMode}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: "startmenu"; Description: "{cm:StartMenuIcon}"; GroupDescription: "{cm:AdditionalIcons}"
Name: "desktopicon"; Description: "{cm:DesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "..\dist\sparkclip.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\THIRD_PARTY_NOTICES.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\{#AppName}"; Filename: "{app}\{#AppExeName}"; Tasks: startmenu
Name: "{userdesktop}\{#AppName}"; Filename: "{app}\{#AppExeName}"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "SparkClip"; ValueData: """{app}\{#AppExeName}"" --minimized"; Flags: uninsdeletevalue; Tasks: autostart and not elevatedmode
Root: HKCU; Subkey: "Software\Microsoft\Clipboard"; ValueType: dword; ValueName: "EnableClipboardHistory"; ValueData: "0"; Tasks: disablewinclip

[Run]
Filename: "{app}\{#AppExeName}"; Parameters: "--install-elevated-task"; Verb: "runas"; Flags: shellexec waituntilterminated skipifsilent; Tasks: elevatedmode
Filename: "schtasks.exe"; Parameters: "/Run /TN ""SparkClipElevated"""; Description: "{cm:LaunchAfter}"; Flags: runhidden nowait postinstall skipifsilent; Tasks: elevatedmode; Check: IsElevatedTaskInstalled
Filename: "{app}\{#AppExeName}"; Description: "{cm:LaunchAfter}"; Flags: nowait postinstall skipifsilent; Check: not IsElevatedTaskInstalled
Filename: "schtasks.exe"; Parameters: "/Run /TN ""SparkClipElevated"""; Flags: runhidden nowait skipifnotsilent; Check: IsElevatedTaskInstalled
Filename: "{app}\{#AppExeName}"; Parameters: "--minimized"; Flags: nowait skipifnotsilent; Check: not IsElevatedTaskInstalled

[Code]
function IsElevatedTaskInstalled: Boolean;
var
  ResultCode: Integer;
begin
  Result := Exec('schtasks.exe', '/Query /TN "SparkClipElevated"', '', SW_HIDE, ewWaitUntilTerminated, ResultCode) and (ResultCode = 0);
end;

{ English is also Setup's fallback. Unless /LANG was supplied, defer to the app
  on Windows UI languages not covered by [Languages]. The low 10 bits of a
  LANGID identify the primary language (English, Ukrainian, Chinese). }
function IsEnglishFallback: Boolean;
var
  PrimaryLanguage: Integer;
begin
  PrimaryLanguage := GetUILanguage and $3FF;
  Result := (ExpandConstant('{param:LANG|}') = '') and
    (PrimaryLanguage <> $09) and (PrimaryLanguage <> $22) and (PrimaryLanguage <> $04);
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  CfgDir, CfgFile, LangCode, StartupVal, TomlText: string;
  PrevClipVal: Cardinal;
begin
  if (CurStep = ssInstall) and WizardIsTaskSelected('disablewinclip') then
  begin
    { 3-state tracking: 0 = was disabled, 1 = was enabled, 2 = registry value did not exist }
    if not RegValueExists(HKEY_CURRENT_USER, 'Software\SparkClip\Install', 'PrevWinClipHistory') then
    begin
      if RegQueryDWordValue(HKEY_CURRENT_USER, 'Software\Microsoft\Clipboard', 'EnableClipboardHistory', PrevClipVal) then
        RegWriteDWordValue(HKEY_CURRENT_USER, 'Software\SparkClip\Install', 'PrevWinClipHistory', PrevClipVal)
      else
        RegWriteDWordValue(HKEY_CURRENT_USER, 'Software\SparkClip\Install', 'PrevWinClipHistory', 2);
    end;
    RegWriteDWordValue(HKEY_CURRENT_USER, 'Software\SparkClip\Install', 'DisabledWinClip', 1);
  end;

  if CurStep = ssPostInstall then
  begin
    CfgDir := ExpandConstant('{userappdata}\SparkClip');
    CfgFile := CfgDir + '\config.toml';
    { Only create initial config.toml on true fresh install (never overwrite missing config when history.db exists) }
    if (not FileExists(CfgFile)) and (not FileExists(ExpandConstant('{localappdata}\SparkClip\history.db'))) then
    begin
      ForceDirectories(CfgDir);
      if ActiveLanguage = 'ukrainian' then
        LangCode := 'uk'
      else if ActiveLanguage = 'chinesesimplified' then
        LangCode := 'zh'
      else if IsEnglishFallback then
        LangCode := ''
      else
        LangCode := 'en';
      if WizardIsTaskSelected('autostart') then
        StartupVal := 'true'
      else
        StartupVal := 'false';
      TomlText := 'startup = ' + StartupVal + #13#10;
      if LangCode <> '' then
        TomlText := 'lang = "' + LangCode + '"' + #13#10 + TomlText;
      SaveStringToFile(CfgFile, TomlText, False);
    end;
  end;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Msg: string;
  ResultCode: Integer;
  DisabledByUs, PrevClipVal, CurClipVal: Cardinal;
begin
  if CurUninstallStep = usPostUninstall then
  begin
    { Remove optional elevated Task Scheduler task if the user enabled it }
    Exec('schtasks.exe', '/Delete /TN "SparkClipElevated" /F', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
    { Restore prior Windows clipboard history state ONLY if SparkClip disabled it and it is still 0 }
    if RegQueryDWordValue(HKEY_CURRENT_USER, 'Software\SparkClip\Install', 'DisabledWinClip', DisabledByUs) and (DisabledByUs = 1) then
    begin
      if RegQueryDWordValue(HKEY_CURRENT_USER, 'Software\Microsoft\Clipboard', 'EnableClipboardHistory', CurClipVal) and (CurClipVal = 0) then
      begin
        if RegQueryDWordValue(HKEY_CURRENT_USER, 'Software\SparkClip\Install', 'PrevWinClipHistory', PrevClipVal) then
        begin
          if PrevClipVal = 1 then
            RegWriteDWordValue(HKEY_CURRENT_USER, 'Software\Microsoft\Clipboard', 'EnableClipboardHistory', 1)
          else if PrevClipVal = 2 then
            RegDeleteValue(HKEY_CURRENT_USER, 'Software\Microsoft\Clipboard', 'EnableClipboardHistory');
        end;
      end;
    end;
    RegDeleteValue(HKEY_CURRENT_USER, 'Software\SparkClip\Install', 'DisabledWinClip');
    RegDeleteValue(HKEY_CURRENT_USER, 'Software\SparkClip\Install', 'PrevWinClipHistory');
    if not UninstallSilent then
    begin
      Msg := CustomMessage('DeleteUserData');
      if MsgBox(Msg, mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
      begin
        DelTree(ExpandConstant('{localappdata}\SparkClip'), True, True, True);
        DelTree(ExpandConstant('{userappdata}\SparkClip'), True, True, True);
      end;
    end;
  end;
end;
