; Trình cài đặt Workbee cho bản exe tải về. Không cần chứng chỉ ký code và không cần quyền quản trị.
; Build: ISCC.exe /DAppVersion=<phiên bản> installer\workbee.iss (sau khi đã build release; CI làm việc này).
#ifndef AppVersion
  #error Truyền phiên bản bằng /DAppVersion=x.y.z
#endif

[Setup]
AppId={{01C4521E-D793-4BE3-AD35-30A088046B95}
AppName=Workbee
AppVersion={#AppVersion}
AppPublisher=Workbee
; WHY lowest: menu chuột phải đăng ký ở HKCU nên không cần quyền quản trị; {autopf} thành thư mục của người dùng.
PrivilegesRequired=lowest
DefaultDirName={autopf}\Workbee
DefaultGroupName=Workbee
OutputDir=output
OutputBaseFilename=WorkbeeSetup
Compression=lzma2
SolidCompression=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
UninstallDisplayIcon={app}\workbee-gui.exe
CloseApplications=yes
; WHY chỉ *.exe: không để Restart Manager gom cả Explorer (đang nạp workbee_shell.dll) vào danh sách ứng dụng cần đóng.
CloseApplicationsFilter=*.exe
RestartApplications=no
; WHY: bộ cài WebView2 để lại thao tác đổi tên chờ khởi động lại; Workbee không cần khởi động lại nên không hỏi người dùng.
RestartIfNeededByRun=no

[Files]
Source: "..\target\release\workbee-gui.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\release\workbee.exe"; DestDir: "{app}"; Flags: ignoreversion
; WHY tên có phiên bản: Explorer nạp DLL này vào tiến trình của nó và giữ file; ghi đè lên bản đang nạp thất bại ở chế độ
; người dùng (cờ thay-sau-khi-khởi-động-lại của Inno cần quyền admin). Bản mới nằm cạnh bản cũ dưới tên khác, `workbee install-integration` đăng ký
; menu trỏ sang tên mới, còn bản cũ bị dọn ở [InstallDelete] (hoặc lần sau nếu Explorer vẫn đang giữ).
Source: "..\target\release\workbee_shell.dll"; DestDir: "{app}"; DestName: "workbee_shell_{#AppVersion}.dll"; Flags: ignoreversion
Source: "bundle\ffmpeg.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "bundle\pdfium.dll"; DestDir: "{app}"; Flags: ignoreversion
Source: "bundle\PDFium-LICENSE.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "bundle\FFMPEG-NOTICE.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "..\packaging\LICENSES-THIRD-PARTY.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "bundle\MicrosoftEdgeWebview2Setup.exe"; DestDir: "{tmp}"; Flags: deleteafterinstall; Check: not WebView2Installed

[InstallDelete]
Type: files; Name: "{app}\workbee_shell*.dll"

[UninstallDelete]
Type: files; Name: "{app}\workbee_shell*.dll"

[Icons]
; WHY AppUserModelID trùng `identifier` của Tauri: Windows chỉ hiện thông báo của app có lối tắt mang đúng ID này.
Name: "{group}\Workbee"; Filename: "{app}\workbee-gui.exe"; Parameters: "--show-khay"; AppUserModelID: "vn.workbee.app"

[Run]
; Workbee cần WebView2 Runtime để mở cửa sổ; Windows 11 có sẵn, Windows 10 có thể thiếu.
Filename: "{tmp}\MicrosoftEdgeWebview2Setup.exe"; Parameters: "/silent /install"; StatusMsg: "Đang cài WebView2 Runtime..."; Flags: waituntilterminated; Check: not WebView2Installed
; Đăng ký menu chuột phải và tự chạy cùng Windows cho người dùng đang cài (HKCU).
Filename: "{app}\workbee.exe"; Parameters: "install-integration"; StatusMsg: "Đang đăng ký menu chuột phải..."; Flags: runhidden waituntilterminated

[UninstallRun]
; Thoát êm trước (huỷ việc đang chạy gọn gàng); taskkill chỉ là phương án cuối nếu app không thoát.
Filename: "{app}\workbee.exe"; Parameters: "quit"; Flags: runhidden waituntilterminated skipifdoesntexist; RunOnceId: "WorkbeeQuitGui"
Filename: "{sys}\taskkill.exe"; Parameters: "/F /IM workbee-gui.exe"; Flags: runhidden waituntilterminated skipifdoesntexist; RunOnceId: "WorkbeeStopGui"
Filename: "{app}\workbee.exe"; Parameters: "uninstall-integration"; Flags: runhidden waituntilterminated; RunOnceId: "WorkbeeUninstallIntegration"

[Code]
// Nâng cấp: nhờ bản đang chạy thoát êm trước khi thay file, thay vì để Restart Manager hay taskkill giết giữa chừng.
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  OldWorkbee: String;
  ResultCode: Integer;
begin
  Result := '';
  OldWorkbee := ExpandConstant('{app}\workbee.exe');
  if FileExists(OldWorkbee) then
    Exec(OldWorkbee, 'quit', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
end;

const
  WebView2Client = '{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}';

function WebView2Installed: Boolean;
var
  Version: String;
begin
  // WHY hai nơi: bản cài cho cả máy nằm ở HKLM (khung nhìn 32-bit), bản cài cho người dùng nằm ở HKCU.
  Result :=
    (RegQueryStringValue(HKLM32, 'SOFTWARE\Microsoft\EdgeUpdate\Clients\' + WebView2Client, 'pv', Version) or
     RegQueryStringValue(HKCU, 'Software\Microsoft\EdgeUpdate\Clients\' + WebView2Client, 'pv', Version)) and
    (Version <> '') and (Version <> '0.0.0.0');
end;
