<p align="center"><img src="assets/quickaccess-mark.png" width="96" alt="DAKSLE DockFind 아이콘"></p>

# DAKSLE DockFind

**단축키 한 번으로 자주 쓰는 폴더·파일·웹 링크를 열고, PC 안의 모든 파일 이름도 바로 찾는 Windows 트레이 런처**입니다.
`Ctrl+Space`를 누르면 마우스가 있는 모니터에 패널이 뜨고, 돋보기를 누르면 PC 전체 파일 검색 영역이 열립니다.

> 옛 이름은 **QuickAccess**입니다(v3.1.0까지). v3.2.0부터 이름만 바뀌었고 실행 파일(`QuickAccess.exe`),
> 설정 폴더(`%APPDATA%\QuickAccess`), 자동 실행 등록은 그대로라 기존 설정이 이어집니다.

![DockFind 패널과 PC 파일 검색](docs/screenshots/dockfind-popup-files-light.png)

## 다운로드

[최신 릴리스](https://github.com/Daksle-number-13/quickaccess-launcher/releases/latest)에서 받습니다.
Windows 10/11 64비트용이며 별도 런타임이 필요 없습니다.

| 파일 | 용도 |
|---|---|
| `DAKSLE-DockFind-Setup-x.y.z.exe` | **설치 파일(권장)**. 관리자 권한 없이 `%LOCALAPPDATA%\Programs\DAKSLE DockFind`에 설치하고 시작 메뉴·바탕화면 바로가기, `설치된 앱`의 제거 항목을 만듭니다. 실행 중인 DockFind는 설치 프로그램이 닫고 바꿉니다. |
| `QuickAccess.exe` | 설치 없이 쓰는 단일 실행 파일 |
| `latest.json`, `QuickAccess.release.json` | 앱 안 업데이트와 파일 검증(SHA-256)용 |

새 버전은 앱 안의 **지금 업데이트** 버튼으로 받습니다(v3.2.0부터).

📘 **사용 설명서**: [PDF](output/pdf/DockFind_User_Manual_KO.pdf) · [Markdown](docs/USER-MANUAL-KO.md) — 실제 화면으로 설치부터 키 조작까지 정리했습니다.

## 주요 기능

### 빠른 실행 패널
- `Ctrl+Space`: 마우스가 있는 모니터의 작업 영역 안에 패널 표시. 다른 창을 누르면 닫힘
- 카드 클릭으로 폴더(탐색기)·파일(연결 프로그램)·웹 링크(기본 브라우저) 열기, 오른쪽 클릭으로 파일 복사·경로 복사, 끌어다 놓기·`Ctrl+C`로 메일·메신저에 파일 첨부(v3.4.0~)
- 이름·경로·웹 주소·**한글 초성**으로 즉시 검색, 방향키·`Home`·`End`·`Page Up/Down`·`Enter`로 조작
- 옮겨지거나 지워진 항목은 빨간 `경로 없음 · 재지정` 카드로 표시하고 눌러서 새 위치 지정
- 등록한 파일의 실제 아이콘 표시, 시스템/밝게/어둡게 화면, 한 줄 2~5열
- 글꼴 선택: 맑은 고딕(기본) 또는 앱에 내장한 **마비옛체**(v3.2.3~, 설치 불필요)

### PC 파일 검색 (v3.2~)
- 패널의 **돋보기**(또는 패널이 떠 있을 때 `Ctrl+Space` 한 번 더)로 오른쪽 검색 영역 열기
- NTFS 드라이브의 파일 목록(MFT)을 직접 읽어 메모리에 색인. Everything 같은 별도 프로그램 불필요
- 새로 만들거나 이름을 바꾸거나 지운 파일을 약 1초 안에 반영(USN 변경 기록)
- `Enter` 열기 · `Ctrl+Enter` 폴더 열기 · 오른쪽 클릭 파일·경로 복사 · 끌어다 놓기·`Ctrl+C`로 첨부, 일치하는 결과 모두 표시(내리면 이어서 불러옴), 자세히 보기(이름·위치·수정한 날짜·크기)와 열 제목 클릭 정렬(v3.5.0~)
- 파일 목록을 읽으려면 **관리자 권한**이 필요합니다. **시작할 때 관리자 권한으로 실행**(v3.2.2~)을 켜 두면
  작업 스케줄러를 통해 로그인할 때마다 확인 창 없이 관리자 권한으로 시작합니다(켤 때 확인 창 1회).
  관리자 권한으로 실행 중이어도 바로가기와 파일은 일반 권한으로 열립니다.

### 등록과 관리
- `Ctrl+Shift+Space`: 탐색기에서 선택한 파일·폴더(없으면 현재 폴더)를 한 번에 등록(최대 50개)
- 설정에서 파일·폴더·웹 링크 추가, 이름·주소 수정, 삭제(실행취소), `↑/↓` 순서 변경(최대 200개)
- 두 전역 단축키 변경(한/영 전환·IDE와 겹치기 쉬운 조합은 경고), Windows 시작 시 자동 실행과 실제 등록 상태 표시
- 설정 내보내기·가져오기(병합/전체 교체, 미리보기), 개인정보를 뺀 진단 정보 복사
- 버튼 한 번 업데이트: 새 EXE를 받아 SHA-256 확인 후 교체·재시작
- 트레이 메뉴: `패널 열기`, `설정`, `종료` / 두 번 실행하면 기존 앱의 패널 표시

설정은 `%APPDATA%\QuickAccess\items.json`(원자 저장, 직전 백업, 손상 복구), 로그는
`%LOCALAPPDATA%\QuickAccess\logs\quickaccess.log`에 있습니다.

## 화면

| 설정 → 바로가기 | 설정 → 화면·패널 |
|---|---|
| ![설정 - 바로가기](docs/screenshots/quickaccess-settings-light.png) | ![설정 - 화면·패널](docs/screenshots/dockfind-settings-appearance-light.png) |

## 배포 무결성과 개인정보

- 공개 배포판에는 Authenticode 코드 서명이 없습니다. Windows가 `알 수 없는 게시자`나 SmartScreen 경고를
  보일 수 있으니 반드시 이 저장소의 공식 릴리스에서 받고, `QuickAccess.release.json`의 SHA-256과 비교하세요.

  ```powershell
  Get-FileHash .\QuickAccess.exe -Algorithm SHA256
  ```

- [SignPath Foundation](https://signpath.org/) 무료 OSS 서명은 아직 적용하지 않았습니다. 서명된 것처럼 보이게 하는
  자동화는 쓰지 않습니다.
- 기본 설정에서는 아무 정보도 외부로 보내지 않습니다. 업데이트 확인(기본 꺼짐)이나 `지금 확인`을 누를 때만
  GitHub 릴리스 공개 정보를 읽으며, 바로가기 이름·경로는 보내지 않습니다.
- PC 파일 검색 색인은 메모리에만 있고 파일로 저장하거나 전송하지 않습니다.

자세한 내용은 [개인정보 및 네트워크 정책](PRIVACY.md), [보안 정책](SECURITY.md),
[제3자 소프트웨어 고지](THIRD_PARTY_NOTICES.md)를 확인하세요.

## 개발

v3부터 앱은 Rust(Win32 + Direct2D)로 만듭니다. 소스는 [`rust/`](rust/README.md), 바뀐 점은 [변경 기록](CHANGELOG.md)에
있습니다. `quickaccess/`, `main.py`는 v2.x Python 판으로, 일치 테스트의 기준 답안 용도로 남겨 두었습니다
([v2.0.2 릴리스](https://github.com/Daksle-number-13/quickaccess-launcher/releases/tag/v2.0.2)).

키보드 전체를 후킹하지 않고 Windows 공식 `RegisterHotKey` API만 씁니다. 패널 표시 성능은
[성능 측정 문서](docs/PERFORMANCE.md)를 참고하세요.

## 테스트

v3 (Rust) 판은 `rust` 폴더에서 다음을 실행합니다. Python 판의 결과를 기록한
답안과 비교하는 일치 테스트도 함께 돌아갑니다.

```powershell
cargo test --locked
```

아래는 v2.x Python 판의 검사입니다.

```powershell
python -m pytest -q -p no:cacheprovider
python -m compileall -q main.py quickaccess tests devtools
python -m pip check
python main.py --smoke-test
```

자동 테스트는 데이터 마이그레이션·원자 저장·손상 복구·설정 가져오기·고정 순서·
검색 순위·핫키 파싱과 롤백·작업 영역 경계 보정·경로 검사 타임아웃과 오래된 결과
무시·탐색기 COM 다중 선택 정책·바로가기(.lnk) 속성 보존·아이콘 캐시/중복 요청
방지·트레이 큐·시작프로그램 실제 상태와 경로 복구·단일 인스턴스 요청 전달·
실행취소·업데이트 확인·실제 Tk 토스트 생성 등을 검사합니다.
`.github/workflows/ci.yml`이 `main` 커밋과 모든 PR마다
Windows 러너에서 이 테스트 스위트를 자동 실행합니다.

팝업 warm path와 one-file 시작 시간은 공유 CI의 불안정한 wall-clock 기준에서
분리합니다. 측정 조건과 릴리스 PC용 선택 게이트는
[성능 측정 문서](docs/PERFORMANCE.md)를 참고하세요.

셸 아이콘 추출(`quickaccess/services/icons.py`)은 별도 `win32ui` 모듈 없이
Windows Shell/GDI API를 직접 사용합니다. 자동 테스트는 캐싱·중복 방지·실패
처리를 검증하며, 실제 Windows API 호출은 릴리스 스모크에서 확인합니다. 실제
아이콘이 카드에 정확히 표시되는지는 배포 전 실제 PC에서 반드시 육안으로
확인하세요.

## 소개 문서와 매뉴얼 갱신

문서용 화면은 실제 앱이 샘플 데이터로 그린 화면입니다. `QuickAccess.exe --capture <폴더>`가
패널·PC 파일 검색·설정 네 화면을 밝게/어둡게 PNG로 저장하며, CI도 PR마다 같은 파일을
`screen-captures` 아티팩트로 올립니다. 필요한 파일을 `docs\screenshots\`에 다음 이름으로 복사합니다.

| 캡처 파일 | 문서용 이름 |
|---|---|
| `popup-light.png` | `quickaccess-popup-light.png` |
| `settings-items-light.png` | `quickaccess-settings-light.png` |
| `settings-shortcuts-light.png` | `quickaccess-settings-shortcuts-light.png` |
| `settings-about-light.png` | `quickaccess-settings-about-light.png` |
| `popup-search-light.png` | `dockfind-popup-search-light.png` |
| `popup-files-light.png` | `dockfind-popup-files-light.png` |
| `popup-files-admin-light.png` | `dockfind-popup-files-admin-light.png` |
| `settings-appearance-light.png` | `dockfind-settings-appearance-light.png` |
| `popup-mabinogi-light.png`, `popup-mabinogi-dark.png` | `dockfind-popup-mabinogi-light.png`, `dockfind-popup-mabinogi-dark.png` |
| `settings-appearance-mabinogi-light.png` | `dockfind-settings-appearance-mabinogi-light.png` |
| `popup-files-dark.png` | `dockfind-popup-files-dark.png` |

```powershell
python devtools\build_user_manual.py
```

최종 PDF는 `output\pdf\DockFind_User_Manual_KO.pdf`에 생성됩니다(Windows는 맑은 고딕,
Linux는 `fonts-nanum`의 나눔바른고딕 사용). 본문은 `docs\USER-MANUAL-KO.md`와 같게 유지하세요.
배포 전에는 Poppler의 `pdftoppm` 등으로 모든 페이지를 PNG로 렌더링해 글자 잘림, 겹침과
이미지 비율을 확인하세요.

## 단일 EXE 빌드

v3 (Rust) 빌드는 Rust(MSVC)와 Windows SDK, Python 3가 있으면 됩니다. 릴리스
조건과 검사 항목은 [배포 정책](docs/RELEASE.md)에 있습니다.

```powershell
.\build-rust.ps1 -Clean -SmokeTest              # v3 공개 빌드 (v버전 태그 필요)
.\build-rust.ps1 -Clean -SmokeTest -AllowDirty  # 태그 없는 확인용 빌드
```

아래는 v2.x Python 빌드입니다.

```powershell
.\build.ps1 -Clean -SmokeTest -PythonExecutable C:\path\to\python.exe
```

실행 파일은 `dist\QuickAccess.exe`이며, 같은 폴더에 검증용 release manifest와
제3자 라이선스 ZIP도 생성됩니다. `quickaccess.spec`는 CustomTkinter의 테마·폰트와
pystray/pywin32 동적 모듈을 명시적으로 수집하고, UPX를 사용하지 않는
one-file/windowed 빌드입니다.

재현 가능한 x64 산출물을 위해 릴리스 빌드는 Windows x64 Python 3.13.15를
정확히 요구합니다. 일반 소스 실행의 최소 버전은 Python 3.11이지만, 다른 버전이나
아키텍처의 런타임이 EXE에 포함되지 않도록 빌드 스크립트가 인터프리터를 검사합니다.

> CustomTkinter의 공식 권장 배포 방식은 onedir입니다. 이 프로젝트는 제품
> 요구사항 때문에 모든 리소스를 수집하는 one-file 사양을 사용합니다. 최종
> 배포 전 반드시 Python이 없는 깨끗한 Windows PC에서 EXE를 검증하세요.

빌드 머신에서 트레이·핫키·Tk 초기화를 짧게 점검하고 자동 종료하려면 다음을
실행합니다. one-file 압축 해제가 끝난 뒤 자동 종료되며, 임시 설정을 사용하므로
실제 JSON이나 시작프로그램 레지스트리는 변경하지 않습니다.

```powershell
.\dist\QuickAccess.exe --smoke-test
```

회사 코드 서명 인증서가 Windows 인증서 저장소의 `My`에 설치되어 있고 Windows
SDK Signing Tools를 사용할 수 있으면, 빌드 후 다음 명령으로 SHA-256
Authenticode 서명과 RFC 3161 타임스탬프를 적용합니다.

```powershell
.\sign.ps1 `
  -CertificateThumbprint YOUR_CODE_SIGNING_CERT_THUMBPRINT `
  -TimestampServer https://YOUR_CA_RFC3161_TIMESTAMP_SERVER
```

스크립트는 Code Signing EKU, 개인 키, 유효기간, 서명 상태와 타임스탬프를 모두
검증하고, 서명 후 바뀐 크기·SHA-256·`Valid` 상태를 manifest에 갱신합니다.
사용자는 서명된 동일 파일로 스모크 테스트를 다시 실행하고, 갱신된 SHA-256을
Release 설명에 기록해야 합니다.

## 실제 환경 릴리스 체크리스트

- Windows 10/11, 표준 사용자 계정, 한글 Windows 사용자명에서 실행
- 100/125/150/200% 혼합 DPI 및 음수 좌표 멀티모니터에서 네 모서리 보정
- 회사 EDR/백신에서 `RegisterHotKey`, 미서명 EXE, 작업 스케줄러 등록 허용 여부
- 인증서를 사용하는 경우 최종 EXE에 Authenticode 서명·타임스탬프 적용 후 재검증
- 미서명 배포라면 Release 안내에 `NotSigned` 상태와 SHA-256 값 명시
- `Ctrl+Space`와 한/영 전환, IDE 자동완성, 업무 앱 단축키 충돌 여부
- Windows 11 탐색기 탭, 검색 결과, OneDrive, UNC/네트워크 경로 빠른 등록
- 부팅 자동 실행(일반·관리자 권한), 동시 두 번 실행, 탐색기 재시작, 종료 후 잔류 프로세스
- 느리거나 연결이 끊긴 네트워크 경로가 UI와 종료를 막지 않는지 확인

Python 스레드에서는 진행 중인 네트워크 파일시스템 호출을 강제 종료할 수
없습니다. 따라서 경로 검사는 2초 후 UI 상태를 `timeout`으로 확정하고, 늦게
끝난 결과는 무시하는 데몬 작업으로 격리합니다.

## 프로젝트 구조

```text
rust/                      # v3 앱 (Rust, Win32 + Direct2D)
├── src/app.rs             # 상태와 이벤트 처리(패널·설정·토스트·업데이트)
├── src/ui/                # 패널(popup), 설정창(settings), 토스트, 그리기, 화면 캡처
├── src/filesearch/        # PC 파일 검색: NTFS MFT 색인, USN 변경 반영
├── src/platform/          # 트레이, 단일 실행, 레지스트리 자동 실행, 관리자 시작 작업, 탐색기
├── src/model.rs           # 설정·항목 모델과 JSON 저장 형식
└── src/updater.rs         # 버튼 한 번 업데이트(SHA-256 검증)
installer/                 # NSIS 설치 파일(setup.nsi)
docs/                      # 사용 설명서, 화면, 릴리스 노트, 제품 소개
output/pdf/                # 사용 설명서 PDF
quickaccess/, tests/       # v2.x Python 판과 테스트(일치 테스트 기준)
```

## 라이선스

[변경 기록](CHANGELOG.md) · [MIT License](LICENSE) ·
[제3자 소프트웨어 고지](THIRD_PARTY_NOTICES.md)
