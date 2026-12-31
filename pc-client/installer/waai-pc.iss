; Wa-Ai の PC 版のインストーラー（Inno Setup 7）。pc-client/installer/build.sh が組む（ISCC /DAppVersion=… /DExe=… /DRoot=…）。UTF-8（BOM つき）。
; - 利用者ごとのプログラムのフォルダ（%LOCALAPPDATA%\Programs\Wa-Ai）へ入れる＝管理者の確認が要らない。
;   C:\Program Files には置かない: PC 版は自分で自分の exe を入れ替えて更新する（app/src/update.rs）ので、普段の権限で書ける所でないと更新が止まる。
; - 動いている PC 版は閉じてから入れ、動いていた時は入れた後に開き直す（静かな入れ方でも）。閉じられない時は何も変えずに中止する。
; - 「Windows の起動で立ち上げる」（HKCU の Run の WaAi）が入の時だけ、その道を新しい場所に直す（切の人には足さない）。
; - 設定・連携の鍵（%USERPROFILE%\.waai）には触らない。アンインストールでも残す（サーバーと同じフォルダを使う）。

#ifndef AppVersion
  #error AppVersion is required
#endif
#ifndef Exe
  #error Exe is required (the built tact.exe of the public flavor)
#endif
#ifndef Root
  #error Root is required (LICENSE, NOTICE.md, licenses)
#endif
#define ExeName "Wa-Ai.exe"
; app/src/consts.rs の PUBLIC（mutex_name・autostart_value）と同じ値
#define AppMutexName "Local\waai"
#define RunValue "WaAi"
#define RunKey "Software\Microsoft\Windows\CurrentVersion\Run"

[Setup]
AppId=io.github.kobaaiapps.waai.pc
AppName=Wa-Ai
AppVerName=Wa-Ai {#AppVersion}
AppVersion={#AppVersion}
VersionInfoVersion={#AppVersion}
AppPublisher=Wa-Ai developers
PrivilegesRequired=lowest
DefaultDirName={autopf}\Wa-Ai
DisableDirPage=yes
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
CloseApplications=no
RestartApplications=no
SetupLogging=yes
OutputBaseFilename=waai-pc-setup-{#AppVersion}
Compression=lzma2/max
SolidCompression=yes
UninstallDisplayName=Wa-Ai
UninstallDisplayIcon={app}\{#ExeName}
SetupIconFile=..\app\assets\tact.ico
WizardStyle=modern

[Languages]
Name: "ja"; MessagesFile: "compiler:Languages\Japanese.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[CustomMessages]
ja.StillRunning=実行中の Wa-Ai を終了できませんでした。Wa-Ai を閉じてから、もう一度実行してください（何も変更していません）。
en.StillRunning=Wa-Ai could not be closed. Close Wa-Ai and run this installer again (nothing was changed).

[Files]
Source: "{#Exe}"; DestDir: "{app}"; DestName: "{#ExeName}"; Flags: ignoreversion
Source: "{#Root}\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Root}\NOTICE.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Root}\THIRD_PARTY_NOTICES.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#Root}\licenses\*"; DestDir: "{app}\licenses"; Flags: ignoreversion recursesubdirs

[Icons]
Name: "{autoprograms}\Wa-Ai"; Filename: "{app}\{#ExeName}"; WorkingDir: "{app}"
Name: "{autodesktop}\Wa-Ai"; Filename: "{app}\{#ExeName}"; WorkingDir: "{app}"

[Run]
Filename: "{app}\{#ExeName}"; WorkingDir: "{app}"; Description: "{cm:LaunchProgram,Wa-Ai}"; Flags: nowait postinstall skipifsilent; Check: NotAdmin
Filename: "{app}\{#ExeName}"; WorkingDir: "{app}"; Flags: nowait skipifnotsilent; Check: WasRunning

[UninstallDelete]
; 自動更新が隣に置く物（.new・.old）
Type: files; Name: "{app}\{#ExeName}.*"

[Code]
var
  Running: Boolean;

{ 管理者で打たれた時は起こさない（管理者のまま動くと、普段の権限の更新・入れ直しで閉じられない） }
function NotAdmin: Boolean;
begin
  Result := not IsAdmin;
end;

function WasRunning: Boolean;
begin
  Result := Running and NotAdmin;
end;

function WaitClosed(Sec: Integer): Boolean;
var I: Integer;
begin
  for I := 1 to Sec * 5 do begin
    if not CheckForMutexes('{#AppMutexName}') then break;
    Sleep(200);
  end;
  Result := not CheckForMutexes('{#AppMutexName}');
end;

{ 起動の登録（Run）が指す exe の道（引用符の中・無ければ空）＝インストーラーになる前の置き方の exe もここで分かる }
function RunExe: String;
var P: Integer;
begin
  Result := '';
  if not RegQueryStringValue(HKCU, '{#RunKey}', '{#RunValue}', Result) then Result := '';
  if Copy(Result, 1, 1) = '"' then begin
    Delete(Result, 1, 1);
    P := Pos('"', Result);
    if P > 0 then Result := Copy(Result, 1, P - 1);
  end;
end;

{ 名前でなく道で選ぶ＝同じ名前の別のアプリは終えない }
procedure KillAt(const Exe, Flags: String);
var
  Locator, Procs, Proc, Path: Variant;
  I, R: Integer;
begin
  if Exe = '' then exit;
  try
    Locator := CreateOleObject('WbemScripting.SWbemLocator');
    Procs := Locator.ConnectServer('.', 'root\cimv2').ExecQuery('SELECT ProcessId, ExecutablePath FROM Win32_Process');
    for I := 0 to Procs.Count - 1 do begin
      Proc := Procs.ItemIndex(I);
      Path := Proc.ExecutablePath;
      if not VarIsNull(Path) then
        if CompareText(Path, Exe) = 0 then
          Exec(ExpandConstant('{sys}\taskkill.exe'), Flags + ' /PID ' + IntToStr(Proc.ProcessId), ExpandConstant('{sys}'), SW_HIDE, ewWaitUntilTerminated, R);
    end;
  except
    Log('KillAt: ' + GetExceptionMessage);
  end;
end;

{ 閉じる頼み → 待つ → 残れば終える。ほかの場所の Wa-Ai が動いている時は False（中止して知らせる）。印（mutex）が無ければ何もしない }
function CloseApp: Boolean;
var New, Old: String;
begin
  Result := True;
  if not CheckForMutexes('{#AppMutexName}') then exit;
  New := ExpandConstant('{app}\{#ExeName}');
  Old := RunExe;
  if CompareText(New, Old) = 0 then Old := '';
  KillAt(New, '');
  KillAt(Old, '');
  if WaitClosed(10) then exit;
  KillAt(New, '/F');
  KillAt(Old, '/F');
  Result := WaitClosed(10);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  Result := '';
  Running := CheckForMutexes('{#AppMutexName}');
  if not CloseApp then Result := CustomMessage('StillRunning');
end;

procedure CurStepChanged(CurStep: TSetupStep);
var V: String;
begin
  if CurStep = ssPostInstall then
    if RegQueryStringValue(HKCU, '{#RunKey}', '{#RunValue}', V) then
      RegWriteStringValue(HKCU, '{#RunKey}', '{#RunValue}', '"' + ExpandConstant('{app}\{#ExeName}') + '"');
end;

function InitializeUninstall: Boolean;
begin
  Result := CloseApp;
  if (not Result) and (not UninstallSilent) then MsgBox(CustomMessage('StillRunning'), mbError, MB_OK);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var V: String;
begin
  if CurUninstallStep = usUninstall then
    if RegQueryStringValue(HKCU, '{#RunKey}', '{#RunValue}', V) then
      if Pos(Lowercase(ExpandConstant('{app}\')), Lowercase(V)) > 0 then
        RegDeleteValue(HKCU, '{#RunKey}', '{#RunValue}');
end;
