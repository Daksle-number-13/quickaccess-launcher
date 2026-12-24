"""Build the Korean DAKSLE DockFind user manual as a PDF.

The text mirrors docs/USER-MANUAL-KO.md; keep the two in step. Screens come
from the real app (`QuickAccess.exe --capture <folder>`, also uploaded by CI
as the `screen-captures` artifact) and live in docs/screenshots/.
"""

from __future__ import annotations

from pathlib import Path
import os
import re

from reportlab.lib import colors
from reportlab.lib.enums import TA_CENTER, TA_LEFT
from reportlab.lib.pagesizes import A4
from reportlab.lib.styles import ParagraphStyle, getSampleStyleSheet
from reportlab.lib.units import mm
from reportlab.pdfbase import pdfmetrics
from reportlab.pdfbase.ttfonts import TTFont
from reportlab.platypus import (
    BaseDocTemplate,
    Flowable,
    Frame,
    Image,
    KeepTogether,
    PageBreak,
    PageTemplate,
    Paragraph,
    Spacer,
    Table,
    TableStyle,
)
from PIL import Image as PILImage


ROOT = Path(__file__).resolve().parents[1]

# The released app is the Rust port; its crate version is the app version.
APP_VERSION = re.search(
    r'^version\s*=\s*"([^"]+)"', (ROOT / "rust" / "Cargo.toml").read_text(encoding="utf-8"), re.MULTILINE
).group(1)
APP_NAME = "DAKSLE DockFind"
APP_AUTHOR = "Daksle"
REVISION_DATE = "2026-12-17"
REPO_URL = "https://github.com/Daksle-number-13/quickaccess-launcher"
INSTALL_DIR = r"%LOCALAPPDATA%\Programs\DAKSLE DockFind"
SETTINGS_DIR = r"%APPDATA%\QuickAccess"
LOG_FILE = r"%LOCALAPPDATA%\QuickAccess\logs\quickaccess.log"

OUTPUT = ROOT / "output" / "pdf" / "DockFind_User_Manual_KO.pdf"
SHOTS = ROOT / "docs" / "screenshots"
BRAND_MARK = ROOT / "assets" / "quickaccess-mark.png"

PAGE_WIDTH, PAGE_HEIGHT = A4
MARGIN_X = 17 * mm
MARGIN_TOP = 17 * mm
MARGIN_BOTTOM = 17 * mm
CONTENT_WIDTH = PAGE_WIDTH - MARGIN_X * 2

# DAKSLE palette (rust/src/ui/theme.rs LIGHT). Yellow is a fill, never text.
BRAND = colors.HexColor("#FFD60A")
INK = colors.HexColor("#1A1C20")
ACCENT_INK = colors.HexColor("#735700")
ACCENT_SOFT = colors.HexColor("#FFF3BF")
TEXT = colors.HexColor("#1A1C20")
MUTED = colors.HexColor("#6A6D74")
LINE = colors.HexColor("#DCDCD4")
SURFACE = colors.HexColor("#F2F2EE")
SUCCESS = colors.HexColor("#178347")
WARNING = colors.HexColor("#A15C00")
WARNING_SOFT = colors.HexColor("#FFF6E5")
DANGER = colors.HexColor("#C4322B")
DANGER_SOFT = colors.HexColor("#FFF0EF")


def _first_existing(*paths: str) -> str | None:
    return next((path for path in paths if path and Path(path).exists()), None)


def register_fonts() -> None:
    windir = os.environ.get("WINDIR", r"C:\Windows")
    regular = _first_existing(
        os.path.join(windir, "Fonts", "malgun.ttf"),
        "/usr/share/fonts/truetype/nanum/NanumBarunGothic.ttf",
        "/usr/share/fonts/truetype/nanum/NanumGothic.ttf",
    )
    bold = _first_existing(
        os.path.join(windir, "Fonts", "malgunbd.ttf"),
        "/usr/share/fonts/truetype/nanum/NanumBarunGothicBold.ttf",
        "/usr/share/fonts/truetype/nanum/NanumGothicBold.ttf",
    )
    mono = _first_existing(
        os.path.join(windir, "Fonts", "consola.ttf"),
        "/usr/share/fonts/truetype/nanum/NanumGothicCoding.ttf",
    )
    if not (regular and bold and mono):
        raise SystemExit("Korean font not found: install Malgun Gothic (Windows) or fonts-nanum (Linux)")
    pdfmetrics.registerFont(TTFont("Body", regular))
    pdfmetrics.registerFont(TTFont("BodyBold", bold))
    pdfmetrics.registerFont(TTFont("Mono", mono))
    pdfmetrics.registerFontFamily("Body", normal="Body", bold="BodyBold", italic="Body", boldItalic="BodyBold")


register_fonts()
BASE = getSampleStyleSheet()

TITLE = ParagraphStyle("Title", parent=BASE["Title"], fontName="BodyBold", fontSize=30, leading=38,
                       textColor=INK, alignment=TA_LEFT, spaceAfter=3 * mm)
SUBTITLE = ParagraphStyle("Subtitle", parent=BASE["Normal"], fontName="Body", fontSize=12.5, leading=20,
                          textColor=MUTED, spaceAfter=6 * mm)
H1 = ParagraphStyle("H1", parent=BASE["Heading1"], fontName="BodyBold", fontSize=19, leading=26,
                    textColor=INK, spaceBefore=0, spaceAfter=2 * mm)
H2 = ParagraphStyle("H2", parent=BASE["Heading2"], fontName="BodyBold", fontSize=12.5, leading=18,
                    textColor=INK, spaceBefore=4 * mm, spaceAfter=2 * mm)
BODY = ParagraphStyle("Body", parent=BASE["BodyText"], fontName="Body", fontSize=9.6, leading=15.2,
                      textColor=TEXT, spaceAfter=1.6 * mm)
CELL = ParagraphStyle("Cell", parent=BODY, fontSize=9, leading=13.6, spaceAfter=0)
CELL_BOLD = ParagraphStyle("CellBold", parent=CELL, fontName="BodyBold")
SMALL = ParagraphStyle("Small", parent=BODY, fontSize=8.4, leading=12.6, textColor=MUTED)
CAPTION = ParagraphStyle("Caption", parent=SMALL, fontSize=8, leading=11.5, alignment=TA_CENTER,
                         spaceBefore=1.4 * mm, spaceAfter=2.5 * mm)
KICKER = ParagraphStyle("Kicker", parent=SMALL, fontName="BodyBold", textColor=ACCENT_INK)
STEP_TITLE = ParagraphStyle("StepTitle", parent=BODY, fontName="BodyBold", fontSize=10.4, leading=15, spaceAfter=0)
STEP_BODY = ParagraphStyle("StepBody", parent=BODY, fontSize=9.2, leading=14.2, textColor=MUTED, spaceAfter=0)


def key(text: str) -> str:
    """Inline keycap-ish markup for a key name."""
    return f'<font name="BodyBold">{text}</font>'


def code(text: str) -> str:
    return f'<font name="Mono">{text}</font>'


class YellowBar(Flowable):
    """The short DAKSLE yellow bar under each chapter title."""

    def __init__(self, width: float = 30 * mm) -> None:
        super().__init__()
        self.width = width
        self.height = 2.4 * mm

    def draw(self) -> None:
        self.canv.setFillColor(BRAND)
        self.canv.roundRect(0, 0, self.width, self.height, self.height / 2, fill=1, stroke=0)


class Badge(Flowable):
    """INK plate with yellow DAKSLE letters (the app's own corner badge)."""

    def __init__(self) -> None:
        super().__init__()
        self.width = 26 * mm
        self.height = 7.5 * mm

    def draw(self) -> None:
        self.canv.setFillColor(INK)
        self.canv.roundRect(0, 0, self.width, self.height, 1.6 * mm, fill=1, stroke=0)
        self.canv.setFillColor(BRAND)
        self.canv.setFont("BodyBold", 11)
        self.canv.drawCentredString(self.width / 2, 2.2 * mm, "DAKSLE")


def screenshot(name: str, max_width: float, caption: str, max_height: float | None = None) -> KeepTogether:
    path = SHOTS / name
    with PILImage.open(path) as image:
        width, height = image.size
    ratio = max_width / width
    if max_height is not None:
        ratio = min(ratio, max_height / height)
    shown = Image(str(path), width=width * ratio, height=height * ratio)
    framed = Table([[shown]], colWidths=[width * ratio], hAlign="CENTER")
    framed.setStyle(TableStyle([
        ("BOX", (0, 0), (-1, -1), 0.8, LINE),
        ("LEFTPADDING", (0, 0), (-1, -1), 0),
        ("RIGHTPADDING", (0, 0), (-1, -1), 0),
        ("TOPPADDING", (0, 0), (-1, -1), 0),
        ("BOTTOMPADDING", (0, 0), (-1, -1), 0),
    ]))
    return KeepTogether([framed, Paragraph(caption, CAPTION)])


def screenshot_pair(left: tuple[str, str], right: tuple[str, str], height: float) -> Table:
    """Two screenshots side by side at the same height, each with a caption."""
    cells = []
    for name, caption in (left, right):
        path = SHOTS / name
        with PILImage.open(path) as image:
            width, tall = image.size
        ratio = min(height / tall, (CONTENT_WIDTH / 2 - 4 * mm) / width)
        shown = Image(str(path), width=width * ratio, height=tall * ratio)
        cells.append([shown, Paragraph(caption, CAPTION)])
    table = Table([cells], colWidths=[CONTENT_WIDTH / 2] * 2, hAlign="CENTER")
    table.setStyle(TableStyle([("ALIGN", (0, 0), (-1, -1), "CENTER"), ("VALIGN", (0, 0), (-1, -1), "TOP")]))
    return table


def step(number: int, title: str, description: str) -> Table:
    badge = Paragraph(f"<b>{number}</b>", ParagraphStyle(f"Badge{number}", parent=BODY, fontName="BodyBold",
                                                       fontSize=11, leading=16, alignment=TA_CENTER, textColor=INK))
    text = [Paragraph(title, STEP_TITLE), Spacer(1, 0.6 * mm), Paragraph(description, STEP_BODY)]
    table = Table([[badge, text]], colWidths=[10 * mm, CONTENT_WIDTH - 10 * mm])
    table.setStyle(TableStyle([
        ("BACKGROUND", (0, 0), (0, 0), BRAND),
        ("BACKGROUND", (1, 0), (1, 0), SURFACE),
        ("VALIGN", (0, 0), (-1, -1), "MIDDLE"),
        ("BOX", (0, 0), (-1, -1), 0.6, LINE),
        ("LEFTPADDING", (0, 0), (0, 0), 1.5 * mm),
        ("RIGHTPADDING", (0, 0), (0, 0), 1.5 * mm),
        ("TOPPADDING", (0, 0), (-1, -1), 2.6 * mm),
        ("BOTTOMPADDING", (0, 0), (-1, -1), 2.6 * mm),
        ("LEFTPADDING", (1, 0), (1, 0), 4 * mm),
        ("RIGHTPADDING", (1, 0), (1, 0), 4 * mm),
    ]))
    return table


def steps(*items: tuple[str, str]) -> list[Flowable]:
    out: list[Flowable] = []
    for number, (title, description) in enumerate(items, 1):
        out += [step(number, title, description), Spacer(1, 2 * mm)]
    return out


def note(title: str, text: str, *, tone: str = "info") -> Table:
    background, accent, bar = {
        "info": (ACCENT_SOFT, ACCENT_INK, BRAND),
        "ok": (colors.HexColor("#EAF6EF"), SUCCESS, SUCCESS),
        "warn": (WARNING_SOFT, WARNING, WARNING),
        "danger": (DANGER_SOFT, DANGER, DANGER),
    }[tone]
    content = Paragraph(f'<font color="{accent.hexval()}"><b>{title}</b></font><br/>{text}', CELL)
    table = Table([[content]], colWidths=[CONTENT_WIDTH])
    table.setStyle(TableStyle([
        ("BACKGROUND", (0, 0), (-1, -1), background),
        ("LINEBEFORE", (0, 0), (0, -1), 3, bar),
        ("LEFTPADDING", (0, 0), (-1, -1), 5 * mm),
        ("RIGHTPADDING", (0, 0), (-1, -1), 5 * mm),
        ("TOPPADDING", (0, 0), (-1, -1), 3 * mm),
        ("BOTTOMPADDING", (0, 0), (-1, -1), 3 * mm),
    ]))
    return table


def grid(rows: list[tuple[str, ...]], widths: list[float], *, header: bool = True) -> Table:
    """A plain table; the first column (and the header row) is bold."""
    data = []
    for r, row in enumerate(rows):
        cells = []
        for c, value in enumerate(row):
            style = CELL_BOLD if (c == 0 or (header and r == 0)) else CELL
            cells.append(Paragraph(value, style))
        data.append(cells)
    total = sum(widths)
    table = Table(data, colWidths=[CONTENT_WIDTH * w / total for w in widths], repeatRows=1 if header else 0)
    commands = [
        ("GRID", (0, 0), (-1, -1), 0.5, LINE),
        ("BACKGROUND", (0, 0), (0, -1), SURFACE),
        ("VALIGN", (0, 0), (-1, -1), "MIDDLE"),
        ("LEFTPADDING", (0, 0), (-1, -1), 3 * mm),
        ("RIGHTPADDING", (0, 0), (-1, -1), 3 * mm),
        ("TOPPADDING", (0, 0), (-1, -1), 2 * mm),
        ("BOTTOMPADDING", (0, 0), (-1, -1), 2 * mm),
    ]
    if header:
        commands.append(("BACKGROUND", (0, 0), (-1, 0), ACCENT_SOFT))
    table.setStyle(TableStyle(commands))
    return table


def chapter(number: int, title: str, kicker: str) -> list[Flowable]:
    return [
        Paragraph(kicker, KICKER),
        Spacer(1, 1 * mm),
        Paragraph(f"{number}. {title}", H1),
        YellowBar(),
        Spacer(1, 4 * mm),
    ]


def bullets(*lines: str) -> Paragraph:
    return Paragraph("<br/>".join(f"•&nbsp;&nbsp;{line}" for line in lines), BODY)


def draw_page(canvas, document) -> None:  # type: ignore[no-untyped-def]
    canvas.saveState()
    page = canvas.getPageNumber()
    if page == 1:
        canvas.setFillColor(BRAND)
        canvas.rect(0, PAGE_HEIGHT - 6 * mm, PAGE_WIDTH, 6 * mm, fill=1, stroke=0)
    else:
        canvas.setStrokeColor(LINE)
        canvas.setLineWidth(0.5)
        canvas.line(MARGIN_X, 12 * mm, PAGE_WIDTH - MARGIN_X, 12 * mm)
        canvas.setFillColor(BRAND)
        canvas.rect(MARGIN_X, 7.2 * mm, 2.2 * mm, 3 * mm, fill=1, stroke=0)
        canvas.setFont("Body", 8)
        canvas.setFillColor(MUTED)
        canvas.drawString(MARGIN_X + 4 * mm, 7.6 * mm, f"{APP_NAME} 사용 설명서  |  v{APP_VERSION}")
        canvas.drawRightString(PAGE_WIDTH - MARGIN_X, 7.6 * mm, str(page))
    canvas.restoreState()


def build_story() -> list[Flowable]:
    story: list[Flowable] = []
    W = CONTENT_WIDTH

    # ── Cover ────────────────────────────────────────────────────────────
    mark = Image(str(BRAND_MARK), width=22 * mm, height=22 * mm)
    story += [
        Spacer(1, 8 * mm),
        Table([[mark, Badge()]], colWidths=[28 * mm, 30 * mm], hAlign="LEFT",
              style=TableStyle([("VALIGN", (0, 0), (-1, -1), "MIDDLE"), ("LEFTPADDING", (0, 0), (-1, -1), 0)])),
        Spacer(1, 6 * mm),
        Paragraph("DockFind", TITLE),
        Paragraph("사용 설명서", ParagraphStyle("CoverSub", parent=TITLE, fontSize=21, leading=28, textColor=MUTED)),
        Spacer(1, 2 * mm),
        Paragraph("자주 여는 폴더·파일·웹 링크를 단축키 한 번으로 열고, PC 안의 모든 파일 이름도 바로 찾는 Windows 트레이 런처", SUBTITLE),
        screenshot("dockfind-popup-files-light.png", W, "Ctrl + Space로 연 패널과 오른쪽 PC 파일 검색 영역 (실제 화면, 샘플 데이터)"),
        Spacer(1, 3 * mm),
        note("3단계면 시작합니다", f"① 설치 파일 실행 → ② {key('Ctrl + Space')}로 패널 열기 → ③ 설정에서 자주 쓰는 폴더·파일·링크 추가", tone="ok"),
        Spacer(1, 6 * mm),
        Paragraph(f"버전 {APP_VERSION}  ·  Windows 10/11 64비트  ·  {REVISION_DATE} 개정  ·  옛 이름 QuickAccess", SMALL),
        PageBreak(),
    ]

    # ── 1. Install ───────────────────────────────────────────────────────
    story += chapter(1, "설치하기", "처음 한 번만")
    story += [Paragraph("설치 파일로 설치 (권장)", H2)]
    story += steps(
        ("설치 파일 받기", f"GitHub 릴리스({REPO_URL}/releases/latest)에서 {code(f'DAKSLE-DockFind-Setup-{APP_VERSION}.exe')}를 받아 실행합니다."),
        ("설치 위치 확인", f"기본 위치는 {code(INSTALL_DIR)}입니다. 바꿀 수 있지만 Program Files처럼 관리자 권한이 필요한 폴더를 고르면 다른 폴더를 고르라는 안내가 나옵니다."),
        ("바로가기 선택", "시작 메뉴 바로가기는 항상 만들고, 바탕화면 바로가기는 체크로 고릅니다."),
        ("마침", "마지막 화면의 '지금 DAKSLE DockFind 실행'을 체크한 채 마치면 바로 실행됩니다."),
    )
    story += [
        bullets(
            "관리자 권한 없이 <b>현재 사용자 전용</b>으로 설치됩니다.",
            f"실행 중인 DockFind(설치 없이 쓰던 {code('QuickAccess.exe')} 포함)는 설치 프로그램이 닫고 교체합니다.",
            f"예전 바로가기·설정({code(SETTINGS_DIR)})과 자동 실행은 그대로 이어지고, 자동 실행 경로는 설치 위치로 바뀝니다.",
        ),
        Paragraph("설치 없이 사용 (포터블)", H2),
        Paragraph(f"같은 릴리스의 {code('QuickAccess.exe')}만 받아 원하는 폴더에 두고 실행해도 됩니다. 실행 파일 이름은 옛 이름을 그대로 씁니다.", BODY),
        Spacer(1, 1 * mm),
        note("Windows 보호 경고가 뜨면", f"코드 서명이 없어 'Windows의 PC 보호' 창이 나올 수 있습니다. GitHub 공식 릴리스에서 받은 파일인지 확인한 뒤 <b>추가 정보 → 실행</b>을 누르세요. 파일 검증값(SHA-256)은 릴리스의 {code('QuickAccess.release.json')}에 있습니다.", tone="warn"),
        Paragraph("처음 실행하면", H2),
        bullets(
            "화면 오른쪽 아래 알림 영역(트레이)에 아이콘이 생기고 'DAKSLE DockFind가 실행 중입니다' 알림이 한 번 나옵니다.",
            "기본으로 <b>다운로드</b>, <b>문서</b> 폴더가 등록되어 있습니다.",
            f"창은 따로 뜨지 않습니다. {key('Ctrl + Space')}를 누르면 패널이 열립니다.",
        ),
        PageBreak(),
    ]

    # ── 2. Panel ─────────────────────────────────────────────────────────
    story += chapter(2, "빠른 실행 패널", "가장 자주 쓰는 화면")
    story += [
        screenshot("quickaccess-popup-light.png", W * 0.55, "기본 패널: DAKSLE 표시 · 바로가기 검색 · 개수 · 돋보기(PC 파일 검색) · 톱니바퀴(설정)"),
        grid([
            ("여는 방법", "동작"),
            (key("Ctrl + Space"), "마우스 커서가 있는 모니터에 패널이 열립니다"),
            ("트레이 아이콘 왼쪽 클릭", "패널 열기"),
            ("트레이 아이콘 오른쪽 클릭", "메뉴: 패널 열기 · 설정 · 종료"),
            (f"{code('QuickAccess.exe')} 다시 실행", "새로 뜨지 않고 실행 중인 앱의 패널이 열립니다"),
        ], [1.1, 2]),
        Spacer(1, 2 * mm),
        Paragraph("패널은 화면 가장자리에서도 작업 영역 안에 들어오도록 자리를 맞추며, <b>다른 창을 누르면 자동으로 닫힙니다.</b> 단, 오른쪽 PC 파일 영역이 열려 있으면 다른 창을 눌러도 닫히지 않습니다(닫기 X나 Esc로 닫고, 다른 앱 뒤에 있을 때 패널 단축키를 누르면 앞으로 나옵니다).", BODY),
        Paragraph("항목 열기", H2),
        bullets(
            "<b>카드 클릭</b>: 폴더는 탐색기, 파일은 연결된 프로그램, 웹 링크는 기본 브라우저로 엽니다. 열면 패널은 닫힙니다.",
            "<b>카드 오른쪽 클릭</b>: '파일 복사'(메일·메신저에서 Ctrl+V로 첨부)와 '경로 복사' 메뉴가 나옵니다. 웹 링크는 경로 복사만 됩니다.",
            "<b>카드 끌어다 놓기</b>(v3.4.0~): 메일 작성 창·메신저·탐색기·브라우저 업로드 칸에 놓으면 파일이 첨부됩니다. 관리자 권한으로 실행 중이면 막힐 수 있어 그때는 파일 복사 후 붙여 넣으세요.",
        ),
        KeepTogether([Paragraph("검색", H2), screenshot("dockfind-popup-search-light.png", W * 0.45, f"초성 검색 예: {code('ㅁㅅ')} → 프로젝트 <b>문서</b>")]),
        bullets(
            "검색 칸에 입력하면 <b>이름, 경로, 웹 주소</b>에서 찾습니다. <b>한글 초성</b>도 됩니다.",
            f"검색 칸에서 {key('Enter')} = 첫 번째 결과 열기, {key('↓')} = 결과 카드로 이동",
            f"{key('Esc')}: 검색어가 있으면 지우고, 비어 있으면 패널을 닫습니다.",
            "바로가기 검색은 <b>등록한 항목만</b> 찾습니다. PC 전체 파일은 돋보기(3장)로 찾습니다.",
        ),
        Paragraph("빨간 카드 (경로 문제)", H2),
        grid([
            ("카드 표시", "뜻", "누르면"),
            ("경로 없음 · 재지정", "파일·폴더가 옮겨졌거나 지워졌습니다", "새 위치를 고르는 창"),
            ("확인 실패 · 재지정", "위치를 확인하지 못했습니다(권한 등)", "새 위치를 고르는 창"),
            ("응답 지연 · 열기 시도", "네트워크 드라이브 등이 늦게 응답합니다", "그대로 열기 시도"),
        ], [1.1, 1.6, 1]),
        PageBreak(),
    ]

    # ── 3. PC file search ────────────────────────────────────────────────
    story += chapter(3, "PC 파일 검색", "v3.2 새 기능")
    story += [
        Paragraph("등록하지 않은 파일도 이름 일부만으로 바로 찾습니다. NTFS 드라이브의 파일 목록(MFT)을 직접 읽어 메모리에 색인하므로 Everything 같은 별도 프로그램이 필요 없습니다.", BODY),
        screenshot("dockfind-popup-files-light.png", W * 0.72, "돋보기를 누르면 창이 오른쪽으로 넓어지며 PC 파일 이름 검색 영역이 열립니다"),
        Paragraph("여는 방법과 닫는 방법", H2),
        bullets(
            f"열기: 패널 오른쪽 위 <b>돋보기</b>를 누르거나, 패널이 떠 있을 때 {key('Ctrl + Space')}를 <b>한 번 더</b> 누릅니다.",
            "바로가기 검색 칸에 써 둔 글자가 있으면 그대로 옮겨 와 바로 찾습니다.",
            f"닫기: 돋보기를 다시 누르기 · 닫기(X) 버튼 · 빈 검색 칸에서 {key('Esc')}. 패널을 다시 열면 항상 기본 크기입니다.",
        ),
        Paragraph("결과 다루기", H2),
        grid([
            ("조작", "동작"),
            (f"{key('Enter')} 또는 클릭", "파일 열기 (검색 칸에서 Enter = 첫 결과)"),
            (f"{key('Ctrl + Enter')} · Ctrl + 클릭", "파일이 있는 폴더를 탐색기로 열기"),
            ("오른쪽 클릭", "파일 복사(붙여넣기로 첨부) · 경로 복사"),
            (f"{key('Ctrl + C')}", "파일 복사 → 메일·메신저에서 Ctrl + V로 첨부"),
            ("끌어다 놓기", "메일·메신저·탐색기로 끌어 첨부 (관리자 실행 중에는 막힐 수 있음)"),
            ("↑ ↓ · Home · End · PgUp · PgDn", "결과 사이 이동 (맨 위에서 ↑ = 검색 칸, ← = 바로가기 카드)"),
        ], [1.2, 2]),
        Paragraph("찾는 규칙", H2),
        bullets(
            "<b>파일·폴더 이름</b>에서 찾습니다(경로는 대상 아님). 대소문자는 구분하지 않습니다.",
            f"띄어 쓴 단어는 <b>모두 들어간 이름</b>만 나옵니다. 예: {code('품질 12월')} → 협력사 품질 보고서_12월.docx",
            "기본 순서: 이름 일치 → 앞부분 일치 → 중간 포함 순, 같은 순위에서는 짧은 이름·폴더가 먼저",
            "<b>자세히 보기·정렬</b>(v3.5.0~): 결과는 이름·위치·수정한 날짜·크기 열로 나오고, 열 제목을 누르면 그 열로 정렬합니다(한 번 더 = 반대로, 세 번째 = 기본 순서). 20만 개가 넘으면 잘 맞는 20만 개 안에서 정렬합니다.",
            "일치하는 파일·폴더를 <b>모두</b> 볼 수 있습니다. 목록 위에 전체 개수가 나오고, 아래로 내리면 다음 결과가 이어서 나옵니다.",
            "대상은 PC에 고정 연결된 <b>NTFS 드라이브</b>(C:, D: 등)입니다. USB 메모리(FAT/exFAT)·네트워크 드라이브는 검색되지 않습니다.",
            "새로 만들거나 이름을 바꾸거나 지운 파일은 <b>약 1초 안에</b> 반영됩니다. 처음 켤 때는 목록을 만드느라 몇 초 걸립니다.",
        ),
        PageBreak(),
        Paragraph("관리자 권한이 필요합니다", H2),
        screenshot("dockfind-popup-files-admin-light.png", W * 0.62, "일반 권한으로 실행 중일 때 나오는 안내 줄"),
        Paragraph("파일 목록(MFT)을 읽으려면 관리자 권한이 필요합니다. 일반 권한으로 실행 중이면 결과 자리에 안내 줄이 나옵니다. 누르면 Windows 확인 창(UAC)이 한 번 뜨고, 승인하면 관리자 권한으로 다시 시작합니다. 설정 → 화면·패널의 <b>관리자 권한으로 다시 시작</b> 버튼도 같습니다.", BODY),
        Spacer(1, 1 * mm),
        Paragraph("PC를 켤 때마다 바로 쓰려면: 시작할 때 관리자 권한으로 실행 (v3.2.2~)", H2),
        Paragraph("Windows는 자동 실행 프로그램을 관리자 권한으로 시작하지 않습니다. 그래서 <b>설정 → 화면·패널 → 시작할 때 관리자 권한으로 실행</b>을 켜 두세요.", BODY),
    ]
    story += steps(
        ("스위치 켜기", "Windows 확인 창(UAC)이 <b>한 번</b> 뜹니다. <b>예</b>를 누릅니다."),
        ("완료 알림 확인", "'이제 Windows를 시작하면 관리자 권한으로 실행됩니다.' 알림이 나오면 끝입니다."),
        ("다음 로그인부터", "확인 창 없이 관리자 권한으로 시작해 PC 파일 검색을 바로 씁니다. 안내 줄의 '관리자 권한으로 다시 시작'도 확인 창 없이 됩니다."),
    )
    story += [
        bullets(
            f"Windows <b>작업 스케줄러</b>에 {code('DAKSLE DockFind Elevated')} 작업이 만들어집니다. 끄면 지웁니다(확인 창이 한 번 뜰 수 있음).",
            "<b>Windows 시작 시 실행</b>(5장)이 켜져 있어야 로그인 때 시작합니다. PC 파일 검색이 켜져 있을 때만 이 항목이 보입니다.",
            "회사 보안 정책으로 작업 스케줄러가 막혀 있으면 켜지지 않습니다. 그때는 안내 줄을 눌러 다시 시작하세요.",
        ),
        note("알아 두세요",
             "• 관리자 권한으로 실행 중이어도 바로가기와 파일은 <b>일반 권한으로</b> 열립니다.<br/>"
             "• 이 기능을 쓰지 않으면 설정 → 화면·패널에서 <b>PC 파일 검색</b>을 끄세요. 돋보기 버튼도 사라지고 색인도 멈춥니다.",
             tone="warn"),
        PageBreak(),
    ]

    # ── 4. Items ─────────────────────────────────────────────────────────
    story += chapter(4, "바로가기 추가·수정·정리", "설정 → 01 바로가기")
    story += [
        Paragraph("설정은 패널의 <b>톱니바퀴</b>, 또는 트레이 아이콘 오른쪽 클릭 → <b>설정</b>으로 엽니다.", BODY),
        screenshot("quickaccess-settings-light.png", W, "설정 → 바로가기: 오른쪽 위 추가 버튼, 각 행의 수정 · 삭제 · 순서 버튼", max_height=78 * mm),
        grid([
            ("버튼", "하는 일"),
            ("＋ 폴더 추가", "폴더 선택 창에서 고른 뒤 표시 이름을 정합니다"),
            ("＋ 파일 추가", "파일(문서, 엑셀, PDF, 프로그램 등)을 고른 뒤 표시 이름을 정합니다"),
            ("＋ 웹 링크", "인터넷 주소 → 표시 이름 순서로 입력합니다"),
            ("수정", "폴더·파일은 <b>표시 이름</b>만, 웹 링크는 <b>주소와 이름</b>을 바꿉니다"),
            ("휴지통", "확인 후 삭제. 하단 알림의 <b>실행취소</b>로 바로 되돌릴 수 있습니다"),
            ("↑ / ↓", "순서 바꾸기 (패널에도 이 순서로 표시)"),
        ], [1, 3]),
        Spacer(1, 2 * mm),
        Paragraph("최대 <b>200개</b>까지 등록할 수 있습니다. 파일·폴더의 <b>경로를 바꾸려면</b> 패널에서 빨간 카드를 누르세요(설정의 '수정'은 이름만 바꿉니다).", BODY),
        Paragraph("웹 주소 입력 규칙", H2),
        grid([
            ("입력", "저장 결과"),
            (code("naver.com"), f"{code('https://naver.com')} (앞에 https://가 자동으로 붙음)"),
            (code("http://사내시스템:8080/login"), "그대로 저장"),
            (f"{code('file:///C:/...')}, {code('javascript:...')}", "등록 거부 (http·https만 허용)"),
            ("공백 포함, 아이디:비번@ 포함 주소", "등록 거부"),
        ], [1.3, 1.7]),
        PageBreak(),
        Paragraph(f"탐색기에서 빠른 등록 ({key('Ctrl + Shift + Space')})", H2),
    ]
    story += steps(
        ("탐색기에서 선택", "등록할 파일·폴더를 선택합니다. 선택이 없으면 지금 보고 있는 폴더가 등록됩니다."),
        ("단축키 누르기", f"탐색기 창이 앞에 있는 상태에서 {key('Ctrl + Shift + Space')}를 누릅니다."),
        ("결과 확인", "'선택한 항목 ○개를 한 번에 등록했습니다.' 알림이 나옵니다. 이미 등록된 항목은 건너뜁니다."),
    )
    story += [
        bullets(
            "한 번에 최대 <b>50개</b>까지 등록됩니다.",
            "'내 PC', 휴대폰처럼 실제 경로가 없는 항목이 섞이면 아무것도 등록하지 않습니다.",
        ),
        PageBreak(),
    ]

    # ── 5. Shortcuts ─────────────────────────────────────────────────────
    story += chapter(5, "단축키와 Windows 시작 시 실행", "설정 → 02 단축키·시작")
    story += [
        screenshot("quickaccess-settings-shortcuts-light.png", W, "단축키 두 칸과 Windows 시작 시 실행 스위치", max_height=72 * mm),
        Paragraph("두 칸에 입력한 뒤 <b>변경사항 적용</b>을 누릅니다.", BODY),
        grid([
            ("칸", "기본값", "하는 일"),
            ("패널 열기", code("ctrl+space"), "패널 열기 / 열린 상태에서 다시 누르면 PC 파일 검색 영역 열고 닫기"),
            ("탐색기에서 빠른 등록", code("ctrl+shift+space"), "탐색기 선택 항목 등록"),
        ], [1.1, 1, 2.2]),
        Spacer(1, 2 * mm),
        bullets(
            f"입력은 {code('ctrl+alt+k')}처럼 <b>보조키 + 키 하나</b>를 + 로 잇습니다. 보조키(ctrl, alt, shift, win)가 하나 이상 필요합니다.",
            "쓸 수 있는 키: 영문자, 숫자, F1~F24, numpad0~9, space, enter, home, end 등",
            "다른 프로그램이 이미 쓰는 조합이면 등록에 실패하고 <b>기존 단축키가 그대로 유지</b>됩니다.",
            f"{code('ctrl+space')}는 Windows <b>한/영 전환</b>이나 개발 도구 자동완성과 겹칠 수 있습니다. 겹치면 {code('ctrl+alt+space')} 등으로 바꾸세요.",
        ),
        Paragraph("Windows 시작 시 실행", H2),
        Paragraph("스위치를 켜면(기본 켜짐) 로그인할 때 DockFind가 트레이에서 자동으로 시작합니다. 옆에 <b>실제 상태</b>가 표시됩니다.", BODY),
        grid([
            ("표시", "뜻"),
            ("실제 상태 · 정상 등록", "현재 실행 파일로 등록됨"),
            ("실제 상태 · 미등록", "등록 안 됨"),
            ("실제 상태 · 이전 경로", "옛 위치의 EXE가 등록되어 있음 (앱이 현재 경로로 바로잡습니다)"),
            ("실제 상태 · 확인 불가", "회사 보안 정책 등으로 확인하지 못함"),
        ], [1.2, 2.5]),
        PageBreak(),
    ]

    # ── 6. Appearance ────────────────────────────────────────────────────
    story += chapter(6, "화면·패널 설정", "설정 → 03 화면·패널")
    story += [
        screenshot("dockfind-settings-appearance-light.png", W, "화면 스타일, 글꼴, 열 수, PC 파일 검색, 시작할 때 관리자 권한으로 실행", max_height=80 * mm),
        grid([
            ("항목", "선택지"),
            ("화면 스타일", "시스템(Windows 설정을 따름) / 밝게 / 어둡게"),
            ("글꼴 (v3.2.3~)", "맑은 고딕(기본) / 마비옛체. 누르는 즉시 모든 화면과 검색창에 적용"),
            ("패널 레이아웃", "한 줄에 2열 / 3열(기본) / 4열 / 5열"),
            ("PC 파일 검색", "켜기(기본)·끄기, 상태 표시, 관리자 권한으로 다시 시작 버튼"),
            ("시작할 때 관리자 권한으로 실행", "끄기(기본)·켜기. PC 파일 검색이 켜져 있을 때만 보임(3장)"),
        ], [1.3, 3]),
        Spacer(1, 2 * mm),
        Paragraph("PC 파일 검색 상태 표시: <b>사용 중 · ○개</b>(정상) / 목록 만드는 중 · ○개 / 관리자 권한 필요 / 사용할 수 없음 / 꺼짐", BODY),
        Paragraph("마비옛체는 앱 안에 들어 있어 따로 설치하지 않아도 되고, PC 전체에 설치되지도 않습니다. 글꼴에 없는 일부 기호는 Windows 기본 글꼴로 표시됩니다. 이 프로그램에는 마비노기가 제공한 마비옛체 서체가 적용되어 있습니다(저작권 ㈜넥슨코리아, 사용 조건은 설치 폴더의 FONT-LICENSE-Mabinogi.txt).", BODY),
        Spacer(1, 2 * mm),
        screenshot_pair(
            ("dockfind-popup-mabinogi-light.png", "마비옛체 글꼴"),
            ("dockfind-popup-mabinogi-dark.png", "마비옛체 · 어둡게 스타일"),
            62 * mm,
        ),
        PageBreak(),
    ]

    # ── 7. About ─────────────────────────────────────────────────────────
    story += chapter(7, "업데이트, 설정 백업, 앱 정보", "설정 → 04 앱 정보")
    story += [
        screenshot("quickaccess-settings-about-light.png", W, "업데이트 · 설정 백업 · 버전 · 진단 정보 · 프로그램 종료", max_height=85 * mm),
        Paragraph("업데이트", H2),
        bullets(
            "<b>업데이트</b> 스위치(기본 꺼짐)를 켜면 앱이 시작할 때마다 새 버전을 확인합니다. 스위치와 상관없이 <b>지금 확인</b>으로 바로 확인할 수 있습니다.",
            "새 버전이 있으면 알림에 <b>지금 업데이트</b> 버튼이 나옵니다. 누르면 새 EXE를 내려받아 검증값(SHA-256)을 확인한 뒤 교체하고 다시 시작합니다.",
            "실패하면(인터넷 끊김, 폴더 쓰기 권한 없음 등) 알림의 <b>다운로드 페이지</b> 버튼으로 직접 받으세요.",
        ),
        Paragraph("설정 백업", H2),
        bullets(
            "<b>내보내기</b>: 바로가기와 앱 설정을 JSON 파일로 저장합니다.",
            "<b>가져오기</b>(2MB 이하): 방식 선택 창에서 <b>예</b> = 기존 설정에 병합, <b>아니요</b> = 전체 교체, <b>취소</b> = 중단 → 추가·변경·건너뜀·제거 개수 미리보기 → 적용",
            "전체 교체는 한 번 더 확인합니다(자동으로 되돌릴 수 없음). 단축키·화면·자동 실행 설정도 바뀝니다.",
        ),
        Paragraph("진단 정보 복사", H2),
        Paragraph("오류 문의용 정보를 클립보드에 복사합니다. 등록한 이름·경로·웹 주소와 Windows 사용자 이름은 넣지 않습니다.", BODY),
        PageBreak(),
    ]

    # ── 8. Quit / uninstall ──────────────────────────────────────────────
    story += chapter(8, "종료·제거", "필요할 때")
    story += [
        bullets(
            "<b>완전히 종료</b>: 트레이 아이콘 오른쪽 클릭 → 종료, 또는 설정 → 앱 정보 → 프로그램 종료",
            "설정 창의 닫기(X) 버튼은 창만 닫습니다. 앱은 트레이에 남아 단축키를 계속 받습니다.",
            f"<b>제거</b>: Windows 설정 → 앱 → 설치된 앱 → DAKSLE DockFind → 제거. 프로그램 폴더, 바로가기, 자동 실행 등록, 관리자 시작 작업(권한 때문에 남을 수 있으니 제거 전에 설정에서 끄기 권장)이 지워지고 바로가기·설정({code(SETTINGS_DIR)})은 다시 설치할 때 쓰도록 남겨 둡니다. 완전히 지우려면 이 폴더를 직접 삭제하세요.",
        ),
        Spacer(1, 4 * mm),
    ]

    # ── 9. Troubleshooting ───────────────────────────────────────────────
    story += chapter(9, "문제 해결", "알아 두면 편리합니다")
    story += [
        grid([
            ("증상", "확인할 것"),
            ("Ctrl + Space를 눌러도 안 열림", "트레이에 아이콘이 있는지 확인. 한/영 전환·다른 프로그램과 겹치면 5장처럼 단축키를 바꾸세요"),
            ("돋보기가 안 보임", "설정 → 화면·패널 → PC 파일 검색이 꺼져 있습니다"),
            ("PC 파일이 안 나옴", "안내 줄이 보이면 눌러 관리자 권한으로 다시 시작. USB·네트워크 드라이브는 대상이 아닙니다"),
            ("PC를 켤 때마다 관리자 안내", "설정 → 화면·패널 → 시작할 때 관리자 권한으로 실행을 켜세요(3장)"),
            ("빨간 '경로 없음' 카드", "카드를 눌러 새 위치 지정. 네트워크 드라이브는 연결 상태를 먼저 확인"),
            ("웹 링크가 안 열림", "인터넷 연결과 Windows 기본 브라우저 확인. 설정 → 수정에서 주소 확인"),
            ("'지금 업데이트' 실패", "알림의 다운로드 페이지에서 설치 파일을 받아 다시 설치"),
            ("설치 중 '닫지 못했습니다'", "관리자 권한으로 실행 중인 DockFind는 설치 프로그램이 닫지 못할 수 있습니다. 트레이 → 종료 후 다시 시도"),
            ("설정 파일이 깨졌다는 알림", f"앱이 직전 백업 또는 기본값으로 자동 복구한 것입니다. 원본은 {code(SETTINGS_DIR)}에 보관됩니다"),
            ("오류 기록이 필요함", code(LOG_FILE)),
        ], [1.15, 2.6]),
        PageBreak(),
    ]

    # ── 10. Keys ─────────────────────────────────────────────────────────
    story += chapter(10, "키 조작 한눈에 보기", "책상 옆에 두고 보세요")
    story += [
        grid([
            ("키", "위치", "동작"),
            ("Ctrl + Space", "어디서나", "패널 열기 / 열려 있으면 PC 파일 검색 열고 닫기"),
            ("Ctrl + Shift + Space", "탐색기", "선택 항목(없으면 현재 폴더) 등록"),
            ("Enter", "검색 칸", "첫 결과 열기"),
            ("Enter · Space", "카드에 선택이 있을 때", "열기"),
            ("↑ ↓ ← →", "카드", "카드 사이 이동"),
            ("Home · End · PgUp · PgDn", "카드·결과 목록", "처음 · 끝 · 한 화면씩 이동"),
            ("Tab · Shift + Tab", "패널", "검색 칸·버튼·카드 사이 이동"),
            ("Ctrl + F", "패널", "바로가기 검색 칸으로"),
            ("Esc", "패널", "검색어 지우기 → 한 번 더 누르면 닫기"),
            ("Ctrl + Enter · Ctrl + 클릭", "PC 파일 결과", "파일이 있는 폴더 열기"),
            ("Ctrl + C", "카드·PC 파일 결과", "파일 복사(Ctrl + V로 첨부)"),
            ("끌어다 놓기", "카드·PC 파일 결과", "다른 앱에 파일 첨부"),
            ("오른쪽 클릭", "카드·PC 파일 결과", "파일 복사 · 경로 복사"),
        ], [1.3, 1.1, 2]),
        Spacer(1, 6 * mm),
        note("문의·최신 버전", REPO_URL),
    ]
    return story


def build() -> None:
    OUTPUT.parent.mkdir(parents=True, exist_ok=True)
    frame = Frame(MARGIN_X, MARGIN_BOTTOM, CONTENT_WIDTH, PAGE_HEIGHT - MARGIN_TOP - MARGIN_BOTTOM,
                  leftPadding=0, rightPadding=0, topPadding=0, bottomPadding=0)
    document = BaseDocTemplate(
        str(OUTPUT),
        pagesize=A4,
        leftMargin=MARGIN_X,
        rightMargin=MARGIN_X,
        topMargin=MARGIN_TOP,
        bottomMargin=MARGIN_BOTTOM,
        title=f"{APP_NAME} 사용 설명서",
        author=APP_AUTHOR,
        subject=f"{APP_NAME} v{APP_VERSION} Korean user manual",
        creator="DockFind project",
    )
    document.addPageTemplates(PageTemplate(id="manual", frames=[frame], onPage=draw_page))
    document.build(build_story())
    print(OUTPUT)


if __name__ == "__main__":
    build()
