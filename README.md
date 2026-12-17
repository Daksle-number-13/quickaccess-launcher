# QuickAccess Launcher

전역 핫키로 마우스 커서 위치에 버튼 패널을 띄우고, 자주 쓰는 Windows
폴더, 파일, 웹 링크를 한 번의 클릭으로 여는 상주형 런처입니다.

## 다운로드

[GitHub Releases](https://github.com/Daksle-number-13/quickaccess-launcher/releases)에서
받습니다. Windows 10/11 x64를 지원하며, Python이나 Visual C++ 재배포 패키지가 필요하지 않습니다.

- **설치 파일(권장)**: `DAKSLE-DockFind-Setup-x.y.z.exe`를 실행하면
  `%LOCALAPPDATA%\Programs\DAKSLE DockFind`에 설치되고 시작 메뉴·바탕화면 바로가기와
  `설치된 앱` 목록의 제거 항목이 생깁니다. 관리자 권한 없이 설치되며, 실행 중인
  DockFind는 설치 프로그램이 닫고 바꿉니다. 기존 설정은 그대로 이어집니다.
- **설치 없이 사용**: `QuickAccess.exe`만 받아 원하는 폴더에서 실행해도 됩니다.

새 버전은 앱 안의 `지금 업데이트` 버튼으로 받을 수 있습니다(v3.2.0부터).

- [최신 Release 및 변경 내용](https://github.com/Daksle-number-13/quickaccess-launcher/releases/latest)
- 이전 Python 판: [v2.0.2](https://github.com/Daksle-number-13/quickaccess-launcher/releases/tag/v2.0.2)

Rust 소스는 [`rust/`](rust/README.md)에 있고, 바뀐 점은 [변경 기록](CHANGELOG.md)에
정리했습니다.

처음 사용하는 분은 실제 화면이 포함된 DockFind 사용 설명서
([PDF](output/pdf/DockFind_User_Manual_KO.pdf) · [Markdown](docs/USER-MANUAL-KO.md))를
따라 하면 됩니다.

기능과 도입 전후 비교, 실제 동작 예시는
[QuickAccess 제품 소개](docs/quickaccess-introduction.html)에서 볼 수 있습니다.

현재 공개 배포판에는 Authenticode 코드 서명이 적용되지 않았습니다. Windows에서
`알 수 없는 게시자` 또는 SmartScreen 경고가 표시될 수 있으므로 반드시 이 저장소의
공식 Release에서 다운로드하고, 각 Release 안내에 적힌 SHA-256 값과 파일 해시를
비교하세요.

```powershell
Get-FileHash .\QuickAccess.exe -Algorithm SHA256
```

[SignPath Foundation](https://signpath.org/) 무료 OSS 서명 프로그램은 아직 적용되지
않았으며, 프로젝트의 공개 사용자·기여·외부 소개가 충분히 쌓인 뒤 재신청할
예정입니다. 현재 릴리스가 서명된 것처럼 보이게 하는 자동화는 사용하지 않습니다.

### 배포 무결성과 개인정보

- 공개 소스는 GitHub Actions에서 자동 테스트합니다.
- 공개 EXE의 서명 여부와 SHA-256 값은 각 Release 안내에 명시합니다.
- 기본 설정에서는 정보를 외부 시스템으로 전송하지 않습니다.
- 사용자가 `새 버전 자동 확인`을 직접 켠 경우에만
  [GitHub Releases API](https://docs.github.com/en/rest/releases/releases#get-the-latest-release)에서
  공개 릴리스 정보만 확인하며, 저장된 바로가기 이름과 경로는 전송하지 않습니다.

자세한 내용은 [개인정보 및 네트워크 정책](PRIVACY.md),
[보안 정책](SECURITY.md), [제3자 소프트웨어 고지](THIRD_PARTY_NOTICES.md)를
확인하세요.

## 동작 화면

`Ctrl+Space`를 누르면 마우스 커서가 있는 모니터에 빠른 실행 패널이 즉시
표시됩니다. 정상 경로는 한 번의 클릭으로 열고, 찾을 수 없는 경로는 같은
카드에서 바로 재지정할 수 있습니다.

v2.0.2는 단축키를 누른 시점의 좌표를 저장하지 않고, 패널을 **실제로 표시하기
직전의 현재 커서 위치**를 사용합니다. 빠르게 다른 모니터로 커서를 옮겨도 최신
위치를 기준으로 표시하며 화면 가장자리에서는 작업 영역 안쪽으로 보정합니다.
v2.0.2를 실제 100%·200%·100% 혼합 DPI 3모니터에서 측정한 결과,
명령→창 노출 p95 12.7ms, 36/36회 표시 성공과 재렌더 0회를 기록했습니다. 조건과 한계는
[성능 측정 문서](docs/PERFORMANCE.md)를 참고하세요.

![QuickAccess 빠른 실행 패널](docs/screenshots/quickaccess-popup-light.png)

환경 설정에서는 파일·폴더뿐 아니라 인터넷 링크도 추가할 수 있으며, 화면 스타일,
패널 열 수, 전역 단축키와 Windows 자동 실행을 한곳에서 변경할 수 있습니다.

![QuickAccess 환경 설정](docs/screenshots/quickaccess-settings-light.png)

## 주요 기능

- `Ctrl+Space`: 커서가 있는 모니터의 작업 영역 안에 런처 패널 표시
- `Ctrl+Shift+Space`: 현재 활성화된 파일 탐색기의 선택 항목 또는 폴더 등록
  (여러 항목을 선택하면 선택 순서대로 한 번에 등록하며, 최대 50개)
  (바로가기(`.lnk`)는 실행 인수·작업 폴더 같은 Windows 속성을 보존하도록
  바로가기 파일 자체를 등록)
- 파일·폴더·웹 링크 추가, 이름/링크 수정, 삭제(실행취소 지원), `▲/▼` 고정 순서 변경
  (전체 바로가기는 안정적인 상주 성능을 위해 최대 200개)
- 시스템/밝게/어둡게 화면 스타일, 2~5열 격자, 두 전역 핫키 변경
  (`Ctrl+Space`처럼 IME·IDE와 자주 겹치는 조합은 설정에서 경고 표시)
- 패널에서 이름·경로·웹사이트 주소·한글 초성으로 즉시 검색하고, 방향키·
  `Home`·`End`·`Page Up/Down`·`Enter`만으로 실행
- 패널에서 우클릭으로 경로를 클립보드에 복사
- 등록한 파일의 실제 확장자 아이콘을 백그라운드에서 불러와 표시(셸 아이콘 추출은
  핫키 표시 경로와 분리하며, 준비 전이나 실패 시 기본 아이콘을 그대로 사용)
- 누락 경로는 빨간 `경로 없음` 카드로 표시해 재지정하고, 응답 지연 경로는 사용자가 직접
  열기를 시도할 수 있도록 구분
- 시스템 트레이 메뉴: `패널 열기`, `설정`, `종료`
- 사용자별 자동 실행 상태 확인·이전 EXE 경로 자동 복구, 한글 경로 및 UTF-8 JSON 지원
- 두 번 실행하면 새 프로세스를 남기지 않고 기존 앱의 패널 또는 설정창을 표시
- Windows 11 계열 카드 UI, 저장되는 밝기 모드, 혼합 DPI 모니터 대응
- 설정에서 새 버전 자동 확인을 켜면 GitHub 릴리스를 확인해 앱 알림으로 안내
  (기본값은 꺼짐, 같은 버전은 한 번만 표시)
- 환경 설정을 `바로가기 / 단축키·시작 / 화면·패널 / 앱 정보`로 분리하고,
  설정 가져오기·내보내기와 개인정보를 제외한 진단 정보 복사 제공
- `앱 정보`에서 현재 앱 버전과 공개 제작자 이름(`Daksle`) 확인
- 설정 저장 위치: `%APPDATA%\QuickAccess\items.json`
  (원자 저장과 직전 백업, 제한된 손상 스냅샷으로 실수·파일 손상 복구)
- 로그 위치: `%LOCALAPPDATA%\QuickAccess\logs\quickaccess.log`

키보드 전체를 후킹하는 라이브러리 대신 Windows 공식 `RegisterHotKey` API를
사용합니다. 관리자 권한은 필요하지 않습니다.

## 개발 환경 실행

지원 환경은 Windows 10/11 x64와 Python 3.11 이상입니다.

```powershell
python -m pip install -r requirements-dev.txt
python main.py
```

실행하면 일반 창은 뜨지 않고 시스템 트레이에 상주합니다. 첫 실행 시 다음
기본 항목이 생성됩니다.

- 현재 사용자의 `Downloads`
- 현재 사용자의 `Documents`

명세에 맞춰 부팅 시 자동 실행 기본값은 켜져 있습니다. 원하지 않으면 트레이
아이콘을 우클릭하고 `설정`에서 끌 수 있습니다. 회사 정책이 레지스트리 등록을
막아 사용자가 자동 실행을 변경하지 못하면 이전 상태로 되돌리고 알림을 표시합니다.
앱 시작 중 기존 등록 경로 복구가 차단된 경우에는 저장된 선호값을 유지하고 경고합니다.

## 사용법

1. `Ctrl+Space`를 누릅니다.
2. 원하는 버튼을 클릭합니다.
3. 항목 관리는 패널 우측 위 `⚙ 설정` 또는 트레이의 `설정`에서 합니다.

탐색기 빠른 등록은 등록할 파일이나 폴더가 보이는 탐색기를 먼저 활성화한 뒤
`Ctrl+Shift+Space`를 누릅니다. 선택된 항목이 있으면 최대 50개를 선택 순서대로
한 번에 등록하고, 없으면 현재 폴더를 등록합니다. 중간 항목이 가상 위치처럼
안전하게 해석되지 않으면 일부만 저장하지 않고 전체 요청을 취소합니다. Quick
Access, 내 PC 등 실제 파일시스템 경로가 아닌 가상 위치는 등록하지 않습니다.

`Ctrl+Space`가 IME, IDE 또는 사내 프로그램과 충돌하면 설정에서 두 핫키를
변경할 수 있습니다. 새 조합을 Windows에 등록하지 못하면 기존 핫키가 유지되고
JSON도 변경되지 않습니다.

환경 설정의 `화면 스타일`에서 Windows 설정을 따르는 `시스템`, 항상 밝은
`밝게`, 항상 어두운 `어둡게` 중 하나를 선택할 수 있습니다. 선택값은 즉시
적용되고 다음 실행에도 유지됩니다.

새 버전으로 교체할 때는 구버전을 트레이 메뉴에서 완전히 종료한 뒤, 새 EXE를
최종 보관 위치에 두고 한 번 실행하세요. 구버전이 살아 있는 동안 새 EXE를 실행하면
단일 인스턴스 보호에 따라 기존 버전의 패널만 열립니다. 구버전을 종료하고 새 버전을
실행하면 자동 실행이 켜진 경우 다음 부팅 경로도 새 EXE 위치로 복구됩니다.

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
- 회사 EDR/백신에서 `RegisterHotKey` 및 미서명 PyInstaller EXE 허용 여부
- 인증서를 사용하는 경우 최종 EXE에 Authenticode 서명·타임스탬프 적용 후 재검증
- 미서명 배포라면 Release 안내에 `NotSigned` 상태와 SHA-256 값 명시
- `Ctrl+Space`와 한/영 전환, IDE 자동완성, 업무 앱 단축키 충돌 여부
- Windows 11 탐색기 탭, 검색 결과, OneDrive, UNC/네트워크 경로 빠른 등록
- 부팅 자동 실행, 동시 두 번 실행, 탐색기 재시작, 종료 후 잔류 프로세스
- 느리거나 연결이 끊긴 네트워크 경로가 UI와 종료를 막지 않는지 확인

Python 스레드에서는 진행 중인 네트워크 파일시스템 호출을 강제 종료할 수
없습니다. 따라서 경로 검사는 2초 후 UI 상태를 `timeout`으로 확정하고, 늦게
끝난 결과는 무시하는 데몬 작업으로 격리합니다.

## 프로젝트 구조

```text
quickaccess/
├── app.py                 # Tk 메인 스레드 컨트롤러
├── commands.py            # 백그라운드 → UI 명령 큐
├── models.py              # 설정 및 항목 도메인 모델
├── storage.py             # UTF-8 JSON 원자 저장/복구
├── ui/                    # 팝업, 설정창, 입력/토스트
└── services/              # 핫키, 트레이, COM, 검사, 레지스트리 등
tests/                     # 자동 단위 및 서비스 테스트
quickaccess.spec           # 단일 EXE PyInstaller 구성
```

## 라이선스

[변경 기록](CHANGELOG.md) · [MIT License](LICENSE) ·
[제3자 소프트웨어 고지](THIRD_PARTY_NOTICES.md)
