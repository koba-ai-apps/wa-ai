; 1.66: pc-remote (hand remote receiver) installer - Inno Setup 7. Built by installer/build.sh (ISCC /DAppVersion=... /DSrc=...).
; UTF-8 with BOM (Japanese in [Icons] and [Code]).
; - Installs to C:\Program Files\pc-remote (admin only can write = the receiver exe itself and bin\ are not user-writable;
;   adb and claude it starts are still found in user folders - a later version may pin them).
; - PrepareToInstall: "pc-remote-cmd.exe stop" from the OLD install if present (stops every exe under {app} except update\,
;   fails = abort before anything changes), else schtasks /disable + /end + taskkill /F (the 5 min repetition must not restart
;   the old receiver during the copy; Restart Manager is off). _internal is overwritten in place, never deleted first.
; - CurStepChanged(ssPostInstall) pc-remote-cmd.exe setup: firewall (Program = new exe), scheduled task pc-remote (same name =
;   replaces the python one), builds screencap/chooser into {app}\bin, starts it and checks 127.0.0.1:18777.
;   The data folder (keys, certificates, log, config: DataRel in inst-defines.iss) is never touched.
; - Uninstall: pc-remote-cmd.exe unsetup; asks whether to delete the pairing keys too (default No; silent = keep).
; - 1b-1 : AppId, AppName, AppPublisher, the scheduled task name and the data folder come from inst-defines.iss, written by
;   installer/gen_defaults.py (build.sh passes /DDefsFile=<it>). The own build (own) gives the same values as before; the public build gives Wa-Ai.

#ifndef AppVersion
  #error AppVersion is required (ISCC /DAppVersion=1.66 /DSrc=<dist\pc-remote>)
#endif
#ifndef Src
  #error Src is required
#endif
#ifndef DefsFile
  #error DefsFile is required (ISCC /DDefsFile=<...\inst-defines.iss>, written by installer/gen_defaults.py)
#endif
#include DefsFile

[Setup]
AppId={#AppIdValue}
AppName={#AppNameValue}
AppVerName={#AppNameValue} {#AppVersion}
AppVersion={#AppVersion}
VersionInfoVersion={#AppVersion}
AppPublisher={#PublisherValue}
DefaultDirName={commonpf64}\pc-remote
DisableDirPage=yes
DisableProgramGroupPage=yes
DefaultGroupName={#AppNameValue}
PrivilegesRequired=admin
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
CloseApplications=no
RestartApplications=no
SetupLogging=yes
OutputBaseFilename=pc-remote-setup-{#AppVersion}
Compression=lzma2/max
SolidCompression=yes
#ifdef PublicBuild
; the admin checkbox comes from what this PC has now (CurPageChanged), not from the last run of setup
UsePreviousTasks=no
; the language of Windows (no dialog), so the screens match the texts of the receiver
ShowLanguageDialog=no
UninstallDisplayName={cm:ServerName} {#AppVersion}
#else
UninstallDisplayName={#AppNameValue} (hand remote receiver) {#AppVersion}
#endif
UninstallDisplayIcon={app}\pc-remote.exe
SetupIconFile=pc-remote.ico
WizardStyle=modern

[Languages]
#ifdef PublicBuild
; the first one is used when the language of Windows is none of these
Name: "en"; MessagesFile: "compiler:Default.isl"
#endif
Name: "ja"; MessagesFile: "compiler:Languages\Japanese.isl"
#ifdef PublicBuild

[CustomMessages]
ja.ServerName=Wa-Ai サーバー
en.ServerName=Wa-Ai Server
ja.AdminGroup=権限（ふつうは入れないままにします）:
en.AdminGroup=Permissions (usually leave this off):
ja.AdminTask=管理者のウィンドウも操作する（タスク マネージャーなど、管理者のウィンドウも操作したい時だけ）
en.AdminTask=Also control administrator windows (only if you want to control windows such as Task Manager)
ja.LinkPhone=スマホを連携する
en.LinkPhone=Link a phone
ja.SettingUp=設定しています…
en.SettingUp=Setting up…
ja.CannotStop=実行中の前の版を終了できませんでした（ポート 18777 が使われています）。何も変えずに中止します。
en.CannotStop=The running earlier version couldn't be closed (port 18777 is in use). Nothing was changed.
ja.Incomplete=設定が最後まで完了しませんでした
en.Incomplete=Setup didn't finish completely
ja.LogFile=記録:
en.LogFile=Log:
ja.PurgeAsk=スマホとの連携の鍵と記録も消しますか？%n消すと、スマホの連携をやり直すことになります（PC のアプリの設定は残ります）。%n%n「いいえ」なら残します（入れ直せばそのまま使えます）。
en.PurgeAsk=Also delete the keys of linked devices and the logs?%nIf you delete them, you will have to link your phone again (the settings of the PC app are kept).%n%nChoose "No" to keep them (they are used again if you reinstall).

[Tasks]
Name: "admin"; Description: "{cm:AdminTask}"; GroupDescription: "{cm:AdminGroup}"; Flags: unchecked
#endif

[Files]
Source: "{#Src}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs
#ifdef PublicBuild
; the license texts of this app and of the parts in it (the public copy has them at its root)
Source: "..\..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\NOTICE.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\THIRD_PARTY_NOTICES.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\licenses\*"; DestDir: "{app}\licenses"; Flags: ignoreversion recursesubdirs
#endif

[Dirs]
Name: "{app}\bin"
Name: "{app}\update"

[Icons]
#ifdef PublicBuild
; the names are the same as pc_remote.NET_SHORTCUT / NET_SHORTCUT_EN and the texts that point at these entries
Name: "{group}\Wa-Ai を連携（QR）"; Filename: "{app}\pc-remote.exe"; Parameters: "pair-qr"; WorkingDir: "{app}"; Comment: "Wa-Ai の連携の QR を出す"; Languages: ja
Name: "{group}\Link Wa-Ai (QR)"; Filename: "{app}\pc-remote.exe"; Parameters: "pair-qr"; WorkingDir: "{app}"; Comment: "Show the QR code to link a phone with Wa-Ai"; Languages: en
Name: "{group}\連携した端末"; Filename: "{app}\pc-remote.exe"; Parameters: "devices"; WorkingDir: "{app}"; Comment: "この PC を操作できる端末を見る・取り消す"; Languages: ja
Name: "{group}\Linked devices"; Filename: "{app}\pc-remote.exe"; Parameters: "devices"; WorkingDir: "{app}"; Comment: "See and remove the devices that can control this PC"; Languages: en
Name: "{group}\このネットワークを使う（Wi-Fi）"; Filename: "{app}\pc-remote.exe"; Parameters: "use-network"; WorkingDir: "{app}"; Comment: "今のネットワークで、スマホと Wi-Fi でつなげるようにする"; Languages: ja
Name: "{group}\Use this network (Wi-Fi)"; Filename: "{app}\pc-remote.exe"; Parameters: "use-network"; WorkingDir: "{app}"; Comment: "Let your phone connect over Wi-Fi on the current network"; Languages: en
Name: "{group}\更新を確認"; Filename: "{app}\pc-remote.exe"; Parameters: "update"; WorkingDir: "{app}"; Languages: ja
Name: "{group}\Check for updates"; Filename: "{app}\pc-remote.exe"; Parameters: "update"; WorkingDir: "{app}"; Languages: en
; opened by the receiver at run time: {%USERPROFILE} here would be the profile of the administrator who installed
Name: "{group}\記録を開く"; Filename: "{app}\pc-remote.exe"; Parameters: "open-log"; WorkingDir: "{app}"; Languages: ja
Name: "{group}\Open the log"; Filename: "{app}\pc-remote.exe"; Parameters: "open-log"; WorkingDir: "{app}"; Languages: en
#else
Name: "{group}\Wa-Ai を連携（QR）"; Filename: "{app}\pc-remote.exe"; Parameters: "pair-qr"; WorkingDir: "{app}"; Comment: "Wa-Ai の連携の QR を出す"
Name: "{group}\受け口の版と更新を確かめる"; Filename: "{app}\pc-remote.exe"; Parameters: "update"; WorkingDir: "{app}"
Name: "{group}\受け口の記録を開く"; Filename: "{%USERPROFILE}\{#DataRel}\pc-remote.log"
#endif
#ifdef PublicBuild
; public build: no desktop shortcut (linking is offered by the last page of setup, the PC app and the start menu)
#else
Name: "{userdesktop}\Wa-Ai を連携"; Filename: "{app}\pc-remote.exe"; Parameters: "pair-qr"; WorkingDir: "{app}"; Comment: "Wa-Ai の連携の QR を出す"
#endif

[InstallDelete]
#ifdef PublicBuild
; the desktop shortcut made by earlier public versions
Type: files; Name: "{userdesktop}\Wa-Ai を連携.lnk"
#endif
; アプリの名前を「手元」から「Wa-Ai」に替えた＝古い名前の近道を更新の時に消す（以前のインストーラーからこの名前だった）
Type: files; Name: "{userdesktop}\手元を連携.lnk"
Type: files; Name: "{group}\手元を連携（QR）.lnk"

#ifdef PublicBuild
[Run]
; with a screen only: the last page offers to show the pairing QR (checked by default; runs as the original user)
Filename: "{app}\pc-remote.exe"; Parameters: "pair-qr"; WorkingDir: "{app}"; Description: "スマホを連携する"; Flags: postinstall nowait skipifsilent; Languages: ja
Filename: "{app}\pc-remote.exe"; Parameters: "pair-qr"; WorkingDir: "{app}"; Description: "{cm:LinkPhone}"; Flags: postinstall nowait skipifsilent; Languages: en

#endif
[UninstallRun]
Filename: "{app}\pc-remote-cmd.exe"; Parameters: "unsetup"; WorkingDir: "{app}"; Flags: runhidden waituntilterminated; RunOnceId: "unsetup"

[UninstallDelete]
Type: filesandordirs; Name: "{app}\bin"
Type: filesandordirs; Name: "{app}\update"
Type: files; Name: "{app}\task-filled.xml"

[Code]
var
  Disabled: Boolean;

function Exec1(const F, P: String): Integer;
var R: Integer;
begin
  { working folder = System32 (not the Downloads folder: a bare name would be searched there first) }
  if not Exec(F, P, ExpandConstant('{sys}'), SW_HIDE, ewWaitUntilTerminated, R) then R := -1;
  Result := R;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var Old: String;
begin
  Result := '';
  Disabled := True;
  Old := ExpandConstant('{app}\pc-remote-cmd.exe');
  if FileExists(Old) then begin
    if Exec1(Old, 'stop') <> 0 then
#ifdef PublicBuild
      Result := CustomMessage('CannotStop') + #13#10 + CustomMessage('LogFile') + ' %USERPROFILE%\{#DataRel}\install.log';
#else
      Result := '前の受け口を止め切れませんでした（口 18777 がまだ使われています）。何も変えずにやめます。' + #13#10 +
                '記録: %USERPROFILE%\{#DataRel}\install.log';
#endif
  end else begin
    Exec1(ExpandConstant('{sys}\schtasks.exe'), '/change /tn {#TaskName} /disable');
    Exec1(ExpandConstant('{sys}\schtasks.exe'), '/end /tn {#TaskName}');
    Exec1(ExpandConstant('{sys}\taskkill.exe'), '/F /IM pc-remote.exe /IM pc-remote-cmd.exe');
  end;
end;

#ifdef PublicBuild
{ with a screen: setup asks whether to use the current private network for Wi-Fi (silent installs never ask).
  --admin / --no-admin say how the receiver runs from now on; a silent update says nothing = it stays as it is. }
function SetupArgs: String;
begin
  Result := 'setup';
  if not WizardSilent then Result := 'setup --ask-network';
  if WizardIsTaskSelected('admin') then
    Result := Result + ' --admin'
  else if not WizardSilent then
    Result := Result + ' --no-admin';
end;

{ whether the receiver runs with administrator rights now. No task yet: only where site.json is (kept by updates). }
function AdminNow: Boolean;
begin
  if Exec1(ExpandConstant('{sys}\schtasks.exe'), '/query /tn {#TaskName}') = 0 then
    Result := Exec1(ExpandConstant('{cmd}'), '/c schtasks.exe /query /tn {#TaskName} /xml | findstr.exe /c:"<RunLevel>HighestAvailable"') = 0
  else
    Result := FileExists(ExpandConstant('{app}\site.json'));
end;

var
  TaskPageSet: Boolean;

procedure CurPageChanged(CurPageID: Integer);
begin
  if (CurPageID = wpSelectTasks) and (not TaskPageSet) then begin
    TaskPageSet := True;
    if AdminNow then WizardSelectTasks('admin') else WizardSelectTasks('!admin');
  end;
end;

#endif
{ setup の戻りの値の意味（前は凡例を毎回並べて、0 でも失敗に読めた） }
function SetupWord(R: Integer): String;
begin
  case R of
    0: Result := 'ok';
    1: Result := 'failed (firewall or scheduled task; or a crash, see pc-remote.log)';
    2: Result := 'failed (not the installed exe or not admin)';
    3: Result := 'not listening in 30 s (or the port is held by another program)';
    -1: Result := 'failed (could not start pc-remote-cmd.exe)';
  else
    Result := 'failed';
  end;
end;

procedure CurStepChanged(CurStep: TSetupStep);
var R: Integer;
begin
  if CurStep = ssPostInstall then begin
#ifdef PublicBuild
    WizardForm.StatusLabel.Caption := CustomMessage('SettingUp');
    R := Exec1(ExpandConstant('{app}\pc-remote-cmd.exe'), SetupArgs);
#else
    WizardForm.StatusLabel.Caption := '受け口を入れ替えています…';
    R := Exec1(ExpandConstant('{app}\pc-remote-cmd.exe'), 'setup');
#endif
    Log('pc-remote-cmd.exe setup = ' + IntToStr(R) + ' ' + SetupWord(R) + ' (details in {#DataTilde}/install.log)');
    if (R <> 0) and (not WizardSilent) then
#ifdef PublicBuild
      MsgBox(CustomMessage('Incomplete') + ' (' + IntToStr(R) + ')' + #13#10 + CustomMessage('LogFile') + ' %USERPROFILE%\{#DataRel}\install.log', mbError, MB_OK);
#else
      MsgBox('受け口の入れ替えが最後まで済みませんでした（' + IntToStr(R) + '）。' + #13#10 + '記録: %USERPROFILE%\{#DataRel}\install.log', mbError, MB_OK);
#endif
  end;
end;

procedure DeinitializeSetup();
begin
  { only when this setup disabled it (cancel on the first page / a PC where it was disabled on purpose: leave as is) }
  if Disabled then
    Exec1(ExpandConstant('{sys}\schtasks.exe'), '/change /tn {#TaskName} /enable');
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var D: String;
begin
#ifdef PublicBuild
  { the data folder is shared with the PC app: delete only what this receiver made (before its files are removed) }
  { always ask (not silent): under another admin account %USERPROFILE% is not the folder of the receiver's user }
  if CurUninstallStep = usUninstall then begin
    if not UninstallSilent then
      if MsgBox(CustomMessage('PurgeAsk'), mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
        Exec1(ExpandConstant('{app}\pc-remote-cmd.exe'), 'unsetup --purge');
  end;
#else
  if CurUninstallStep = usPostUninstall then begin
    D := ExpandConstant('{%USERPROFILE}\{#DataRel}');
    if (not UninstallSilent) and DirExists(D) then
      if MsgBox('電話との連携の鍵と記録（' + D + '）も消しますか？' + #13#10 + '消すと、電話の連携をやり直すことになります。' + #13#10 + #13#10 +
                '「いいえ」なら残します（入れ直せばそのまま使えます）。', mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
        DelTree(D, True, True, True);
  end;
#endif
end;
