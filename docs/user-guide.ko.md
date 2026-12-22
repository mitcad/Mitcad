<!-- SPDX-License-Identifier: MIT -->
# MitCad 사용자 가이드 (한국어)

MitCad는 MIT 라이선스로 배포되는 파라메트릭 3D CAD 프로그램입니다. 이
가이드는 MitCad를 설치하고 처음 사용하는 데 필요한 내용을 한국어로
설명합니다. 인터페이스 언어가 한국어일 때 **도움말 › 사용자 가이드**(Help ›
User Guide)는 이 가이드를 엽니다. 이 가이드는 함께 배포된 버전의
[영어 사용자 가이드](user-guide.md)와 같은 버전이며, 아직 번역되지 않은
내용은 각 절의 링크를 따라 영어 가이드에서 볼 수 있습니다.

메뉴와 명령은 한국어 인터페이스의 이름으로 적고, 영어 가이드에서 찾기 쉽도록
처음 나올 때 영어 이름을 괄호 안에 적었습니다. 용어는
[번역 용어집](translations.md#korean-ko)을 따릅니다. 명령 검색은 영어
이름으로도 명령을 찾습니다.

## 목차

- [설치](#설치)
- [언어 설정](#언어-설정)
- [빠른 시작](#빠른-시작)
- [튜토리얼](#튜토리얼)
- [창의 구성](#창의-구성)
- [메시지와 메시지 이력](#메시지와-메시지-이력)
- [키보드와 마우스](#키보드와-마우스)
- [스케치](#스케치)
- [파일과 프로젝트](#파일과-프로젝트)
- [도면](#도면)
- [AI 어시스턴트](#ai-어시스턴트)
- [영어 가이드의 다른 장](#영어-가이드의-다른-장)

## 설치

Windows, Linux, macOS용 설치 파일은 MitCad 릴리스 페이지에서 받습니다.
운영 체제별 설치 방법과 업데이트는 영어 가이드의
[Installation](user-guide/installation.md#installation)을 참고하세요.

## 언어 설정

**설정**(Preferences)의 **일반**(General) 페이지에 있는 **언어**(Language)가
메뉴, 도구 모음, 패널, 대화 상자의 언어를 정합니다. **자동**(Automatic)은
시스템의 첫 번째 언어를 MitCad가 지원하면 그 언어를, 그렇지 않으면 영어를
사용합니다. 한국어 시스템에서는 자동으로 한국어가 선택됩니다. 바뀐 설정은
MitCad를 다시 시작한 뒤에 적용되며, 아직 번역되지 않은 문장은 영어로
보입니다. 한 번만 다른 언어로 실행하려면 `--language ko`처럼 명령줄
옵션을 사용합니다.

명령 검색은 영어 이름으로도 명령을 찾습니다. 예를 들어 "preferences"는
어느 언어에서나 설정을 찾습니다. 사용자가 붙인 이름, 매개변수 이름, 수식,
파일 형식은 그대로 유지됩니다. 피처의 오류 같은 모델의 메시지도 인터페이스
언어로 보이며, 명령줄과 AI 어시스턴트는 영어로 읽습니다. Linux에서 한글이
네모로 보이면 `fonts-noto-cjk` 패키지를 설치하세요. 자세한 내용은
[Language](user-guide/preferences-and-diagnostics.md#language)를 참고하세요.

## 빠른 시작

스케치에서 바디를 만들고 필렛을 주는 순서입니다.

1. **스케치 만들기**(Create Sketch; Alt+S, 또는 S로 명령 검색)를 선택하고
   XY 평면을 클릭하세요. 뷰가 평면 쪽으로 돌아갑니다.
2. **R**(**2점 사각형**, 2-Point Rectangle)을 누르고 원점에서 첫 모서리를
   클릭하세요. 너비 `40`을 입력하고 Tab을 누른 뒤 높이 `25`를 입력하고
   Enter를 누르세요. 입력한 값은 치수와 매개변수(`d1`, `d2`)가 됩니다.
3. **Ctrl+Enter**로 스케치를 완료하세요.
4. **E**(**돌출**, Extrude)를 누르세요. 돌출은 가장 최근의 프로파일을
   사용합니다. `20`을 입력하고 Enter를 누르세요. 뷰의 화살표를 끌어도
   됩니다.
5. **F**(**필렛**, Fillet)를 누르고 윗면을 클릭하세요. 면을 선택하면 그
   면의 모든 모서리가 선택됩니다. 반지름을 입력하고 Enter를 누르세요.
6. 치수를 바꾸려면 **매개변수 편집**(Edit Parameters; **수정** 그룹 또는
   **편집** 메뉴)을 여세요. 값을 두 번 클릭하고 `50`이나 식 `d2 * 2`를
   입력하세요. MitCad가 설계를 다시 계산하며, 필렛은 같은 모서리에
   남습니다.
7. 피처를 편집하려면 타임라인에서 두 번 클릭하세요. 스케치는 스케치
   모드로 열립니다. 편집 하나는 실행 취소(Ctrl+Z) 한 단계입니다.

영어 가이드: [Quick start](user-guide/quick-start.md#quick-start).

## 튜토리얼

시작 페이지의 **튜토리얼**(Tutorials) 버튼이나 **도움말 › 튜토리얼…**은
튜토리얼 카드를 보여 줍니다. 튜토리얼은 설계 옆의 창에서 단계마다 다음에
쓸 버튼, 입력란, 브라우저 행을 표시하고, 그 단계를 마칠 때까지 다른 입력을
막습니다. 튜토리얼이 여러 언어로 있으면 시작 페이지는 인터페이스 언어의
튜토리얼을 먼저 보여 주고 언어를 고를 수 있게 합니다. 한국어 튜토리얼
"첫 부품 만들기: 스케치와 돌출"은 예제 튜토리얼 저장소에 있습니다.
**튜토리얼 나가기**(Leave Tutorial)나 Esc로 언제든지 멈출 수 있습니다.
영어 가이드: [Tutorials](user-guide/tutorials.md#tutorials).

## 창의 구성

창의 위쪽에는 도구 모음, 왼쪽에는 브라우저, 아래쪽에는 타임라인, 오른쪽에는
명령 패널이 있습니다. 방향 큐브는 기본적으로 뷰의 오른쪽 위에 있으며 뷰
안의 어디로든 끌어 옮길 수 있습니다. 도구 모음의 탭과 그룹 이름을 클릭하면
그 그룹의 모든 명령이 메뉴로 열립니다. **S**는 명령 검색을 엽니다.

창의 배치는 **플로팅**(Floating, 기본)과 **도킹**(Docked) 두 가지이며
설정에서 고릅니다. 영어 가이드: [The window](user-guide/the-window.md#the-window),
[Layouts](user-guide/the-window.md#layouts).

## 메시지와 메시지 이력

플로팅 배치에서는 메시지가 타임라인 바로 위의 띠에 표시되고, 도킹
배치에서는 상태 표시줄에 표시됩니다. **보기 › 메시지 이력**(View › Message
History)은 이번 세션의 메시지를 최신 순으로 보여 줍니다. 피처에 대한
메시지를 클릭하면 그 피처가 타임라인과 브라우저에서 선택됩니다.

메시지 이력의 각 행은 도구 설명 끝에 로그 항목 번호를 보여 줍니다. 디버그
로그(**도움말 › 로그 폴더 열기**, Help › Open Log Folder)에는 같은 번호의
`Message log entry 12:` 줄이 있으며, 사용자가 읽은 메시지(인터페이스 언어로
된 설명)와 그 메시지에 이르기까지의 로그 줄이 앞뒤에 있습니다. 로그 자체의
줄은 영어로 유지되므로 문제를 보고할 때 로그를 그대로 첨부하면 됩니다.
영어 가이드:
[Messages and their history](user-guide/the-window.md#messages-and-their-history).

## 키보드와 마우스

키 이름(Ctrl+S, Esc, Tab, Enter)과 단축키 자체는 어느 언어에서나
같습니다. 입력란이나 텍스트 상자에 커서가 있으면 키는 글자로 입력됩니다.
한글 입력 상태에서 단축키가 동작하지 않으면 한/영 키로 영문 입력으로
바꾸세요.

### 키보드 및 마우스 개요

**도움말 › 키보드 및 마우스 개요**(Help › Keyboard and Mouse Overview)는
지금 쓰는 마우스 방식(**마우스 (…)**), 고정된 키(**키**), 그리고 단축키가
있는 모든 명령을 도구 모음의 탭과 그룹별로 한 창에 보여 줍니다. 열은
**키 또는 마우스**와 **동작**입니다. 위쪽의 **검색** 칸에 한글이나 영어로
입력하면(예: `돌출`, `Ctrl`) 키나 동작에 그 글자가 들어 있는 행만 남습니다.

- **PDF로 저장…**(Save as PDF…)은 지금 보이는 행을 인쇄용 요약표로
  저장합니다. 파일 이름은 `MitCad 키보드 단축키.pdf`로 제안되며, 제목,
  마우스 방식, 검색어와 날짜가 위에 적힙니다. 한글은 시스템의 한글 글꼴로
  PDF에 들어갑니다.
- **인쇄…**(Print…)는 같은 요약표를 인쇄합니다. 용지는 **파일 › 인쇄**에서
  고른 A4나 Letter이며, 그 밖에는 시스템의 단위계에 맞춥니다.
- **단축키 변경…**(Change Shortcuts…)은 키보드 단축키 창을 엽니다.

### 키보드 단축키

**도구 › 키보드 단축키**(Tools › Keyboard Shortcuts)에서 명령의 키를
바꿉니다. 명령의 **단축키** 칸을 클릭하거나(행을 고르고 Enter) 새 키를
누르세요. Delete는 키를 지우고, 행의 오른쪽 클릭 메뉴에는 **기본값으로
재설정**(Reset to Default)이 있습니다.

- **키 순서.** 키를 세 개까지 차례로 누르는 순서(예: G, L)도 단축키가 될 수
  있습니다. 세 번째 키에서, 또는 잠시 멈추면 기록이 끝나고, Enter는 지금까지
  누른 키로 끝내며 Esc는 기록을 취소하고 이전 키를 유지합니다.
- **컨텍스트.** 컨텍스트 목록은 한 곳의 키만 보여 줍니다. **3D 뷰**(스케치
  밖), **스케치**, **명령 패널**(명령의 패널이 열려 있는 동안)입니다.
  여러 곳에서 동작하는 명령(명령 검색, 실행 취소, 돌출 등)은 컨텍스트별
  행으로 펼쳐지며, 컨텍스트마다 다른 키를 주면 명령의 행은 **상황에 따라
  다름**(Varies)을 보여 줍니다.
- **충돌.** 같은 곳에서 동작하는 두 명령에 같은 키를 주면 확인 버튼이 그
  사실을 알리고 바꿀 행을 선택합니다. 저장된 키가 충돌하면 바꿀 때까지 그
  키는 꺼지며, **충돌하는 단축키만**(Only conflicting shortcuts)이 그 행만
  보여 줍니다. 꺼진 키를 누르면 메시지 띠에 **키보드 단축키 열기**가
  나타납니다.
- **검색.** 검색 칸은 명령 이름이나 키로 행을 거릅니다.

### 기본 단축키

아래는 기본 키입니다. macOS에서는 Ctrl 대신 Cmd, Alt 대신 Option을
누릅니다.

| 명령 | 키 | 설명 |
|---|---|---|
| 명령 검색 | S | 이름이나 키워드로 명령을 찾습니다. 영어 이름으로도 찾습니다 |
| 최근 명령 | R | 3D 뷰에서 고정한 명령과 최근 명령 20개. 스케치에서 R은 2점 사각형입니다 |
| 새 설계, 열기, 닫기 | Ctrl+N, Ctrl+O, Ctrl+W | 새 설계를 만들고, 설계를 열고, 닫습니다 |
| 저장, 다른 이름으로 저장 | Ctrl+S, Ctrl+Shift+S | `.mitcad` 설계를 저장합니다. 프로젝트에서는 버전도 저장합니다 |
| 설명을 추가해 저장 | Ctrl+Alt+S | 저장하고 설명이 있는 버전을 기록합니다 |
| 버전 기록 | Ctrl+Shift+H | 설계의 버전을 보여 줍니다 |
| 동기화 | Ctrl+Alt+Y | Git 또는 MitCad Cloud 프로젝트의 버전을 주고받습니다 |
| 인쇄 | Ctrl+P | 열린 도면, 스케치 또는 목록을 인쇄합니다 |
| 실행 취소, 다시 실행 | Ctrl+Z, Ctrl+Y | macOS에서 다시 실행은 Shift+Cmd+Z입니다 |
| 맞춤 | F6 | 설계, 또는 선택한 것을 뷰에 맞춥니다 |
| 전체 화면 | F11 | macOS에서는 시스템의 ⌃⌘F입니다 |
| 확인, 취소 | Enter, Esc | 명령을 확정하거나 취소합니다. Esc는 선택도 해제합니다 |
| 반복 | Enter | 명령이 없고 스케치 밖일 때 마지막 명령을 다시 시작합니다 |
| 숨기기/표시 | V | 스케치 밖에서 선택한 바디, 구성요소, 스케치를 숨기거나 표시합니다 |
| 바디 순환 | N | 3D 뷰에서 다음 바디를 선택합니다 |
| 미리 보기 숨기기 | Ctrl 누르고 있기 | 명령 패널이 열려 있는 동안 미리 보기를 숨깁니다 |
| 스케치 만들기 | Alt+S | 평면이나 평평한 면을 고릅니다 |
| 스케치 완료 | Ctrl+Enter | 3D 뷰로 돌아갑니다. 스케치에서 한 일은 실행 취소 한 단계입니다 |
| 선 | L | 선을 이어서 그립니다 |
| 2점 사각형 | R | 스케치에서 |
| 중심 지름 원 | C | 스케치에서 |
| 스케치 치수 | D | 길이, 거리, 각도, 반지름, 지름 |
| 자르기 | T | 교차점 사이의 곡선 부분을 지웁니다 |
| 간격띄우기, 투영, 이동/복사 | O, P, M | 스케치에서 |
| 보조 형상 | X | 선택한 곡선을 보조 형상으로, 또는 다시 일반 곡선으로 |
| 바디 숨기기/표시 | V | 2D 스케치에서 바디를 숨기거나 다시 표시합니다 |
| 구속조건 및 치수 표시/숨기기 | A | 스케치에서 |
| 스케치 구속조건 | Shift+V, Shift+C, Shift+T, Shift+E, Shift+P, Shift+R, Shift+F, Shift+M, Shift+O, Shift+L, Shift+S, Shift+G | 수평/수직, 일치, 접선, 같음, 평행, 직각, 고정/해제, 중간점, 동심, 동일선상, 대칭, 곡률 |
| 삭제 | Delete | 선택한 스케치 형상, 구속조건, 치수를 지웁니다 |
| 복사, 잘라내기, 붙여넣기 | Ctrl+C, Ctrl+X, Ctrl+V | 스케치에서 형상을 구속조건과 치수와 함께 복사합니다 |
| 돌출 | E | 프로파일이나 평평한 면을 돌출합니다 |
| 구멍 | H | 면을 클릭해 구멍 위치를 정합니다 |
| 필렛 | F | 모서리나 면을 둥글게 합니다 |
| 밀기/당기기 | Q | 면을 간격띄우기하거나 모서리를 필렛하거나 프로파일을 돌출합니다 |
| 이동/복사 | M | 바디, 피처 곡선, 구성요소를 옮깁니다 |
| 측정 | I | 거리, 각도, 길이, 넓이, 위치를 잽니다 |
| 댓글 추가 | Shift+N | AI 에이전트를 위한 메모를 면, 모서리, 바디나 설계에 붙입니다 |
| 이름 바꾸기 | F2 | 브라우저 행의 이름을 바꿉니다 |
| 화면 영역에 대한 피드백 보내기 | F9 | 문제가 있는 영역을 끌어서 피드백의 스크린샷으로 보냅니다 |
| 타임라인 검색 | Ctrl+F | 타임라인이나 브라우저에 키보드 포커스가 있을 때 |

마우스로 뷰를 돌리고 옮기는 방법은 **설정 › 탐색**(Preferences ›
Navigation)의 마우스 방식에 따르며, 키보드 및 마우스 개요의 **마우스**
그룹이 지금의 방식을 보여 줍니다. 영어 가이드:
[Commands and shortcuts](user-guide/commands-and-shortcuts.md#commands-and-shortcuts),
[Shortcuts](user-guide/commands-and-shortcuts.md#shortcuts).

## 스케치

스케치는 평면이나 평평한 면 위의 2D 곡선입니다. 선, 사각형, 원, 호와
치수, 구속조건으로 그립니다. 스케치의 **텍스트**(Text) 도구는 한글을
포함한 글자를 곡선으로 만듭니다. 고른 글꼴에 한글이 없으면 시스템의 한글
글꼴에서 글자를 가져옵니다. 영어 가이드: [Sketches](user-guide/sketches.md#sketches),
[Sketch mode](user-guide/sketches.md#sketch-mode).

## 파일과 프로젝트

설계 파일, 폴더, 프로젝트의 이름에 한글을 쓸 수 있습니다. MitCad는 이름을
그대로 저장하고 다시 엽니다. 설계에 저장된 이름(Body1, Sketch1 같은 기본
이름 포함)은 만든 언어 그대로 유지됩니다.
영어 가이드:
[Files and projects](user-guide/files-and-projects.md#files-and-projects),
[Saving and recovery](user-guide/files-and-projects.md#saving-and-recovery),
[MitCad Cloud projects](user-guide/files-and-projects.md#mitcad-cloud-projects).

## 도면

도면의 주석, 표제란, 표, 풍선과 치수 문자에 한글을 쓸 수 있으며 라틴
문자, 숫자와 섞어 써도 됩니다(`M10 볼트`). 한글 한 글자는 1 em 너비로
계산되므로 긴 한글 제목은 표제란의 칸에 맞게 작아집니다. PDF 파일에서
한글은 PDF 리더의 한국어 글꼴(Adobe 한국어 문자 모음, 포함하지 않음)로
표시됩니다. 브라우저의 PDF 뷰어나 아시아 글꼴을 설치한 데스크톱 리더에서
읽을 수 있습니다. **파일 › 인쇄…**(File › Print…)와 SVG 파일은 시스템의
한글 글꼴을 사용하며, DXF와 DWG 파일은 텍스트를 유니코드로 저장합니다.
DXF와 DWG 파일에서 한글이 있는 텍스트는 텍스트 스타일 `Korean`으로
TrueType 글꼴 맑은 고딕(`malgun.ttf`)을 지정하므로, 파일을 여는
프로그램은 그 글꼴이나 대신 쓰는 한국어 글꼴로 표시합니다. 라틴 문자
텍스트는 글꼴 `txt`의 `Standard` 스타일을 그대로 씁니다.

**KS 도면.** 기계 제도의 KS 규격(KS A 0005, KS B 0001)은 MitCad가 따르는
ISO 규칙을 채택하며, 제3각법을 원칙으로 합니다. KS에 맞게 그리려면 ISO
템플릿으로 도면을 시작하고 투상법을 **제3각법**(Third Angle)으로 바꾸며
**표준**(Standard)은 ISO로 두세요. 치수 기입은 KS B ISO 129-1, 기하 공차는
KS A ISO 1101에 해당합니다. 대응표는 영어 가이드의
[KS drawings and Korean text](user-guide/outputs.md#ks-drawings-and-korean-text)에
있습니다. 영어 가이드: [Drawings](user-guide/outputs.md#drawings).

## AI 어시스턴트

**도움말 › AI 어시스턴트 연결…**(Help › Connect AI Assistant…)은 로컬 AI
어시스턴트를 열린 설계에 연결합니다. **보기 › 채팅**(View › Chat)의 내장
채팅에서는 한국어로 질문할 수 있으며, 어시스턴트의 한글 답도 그대로
보입니다. 답의 품질은 설정한 제공자와 모델에 따라 다릅니다. 어시스턴트가
읽는 MitCad의 응답과 오류는 영어로 유지됩니다. 영어 가이드:
[Connect an AI assistant](user-guide/connect-an-ai-assistant.md#connect-an-ai-assistant),
[Chat with an AI agent](user-guide/chat-with-an-ai-agent.md#chat-with-an-ai-agent).

## 영어 가이드의 다른 장

아직 번역되지 않은 장은 영어 가이드에서 읽을 수 있습니다:
[Make](user-guide/make.md#make),
[Create features](user-guide/create-features.md#create-features),
[Modify features](user-guide/modify-features.md#modify-features),
[Browser, timeline and parameters](user-guide/browser-timeline-and-parameters.md#browser-timeline-and-parameters),
[Configurations](user-guide/configurations.md#configurations),
[Appearances and rendering](user-guide/appearances-and-rendering.md#appearances-and-rendering),
[Components and assemblies](user-guide/components-and-assemblies.md#components-and-assemblies),
[Build tab](user-guide/build-tab.md#build-tab),
[More features](user-guide/more-features.md#more-features),
[Libraries](user-guide/libraries.md#libraries),
[Import and export](user-guide/import-and-export.md#import-and-export),
[Outputs](user-guide/outputs.md#outputs),
[Preferences and diagnostics](user-guide/preferences-and-diagnostics.md#preferences-and-diagnostics),
[Command line](user-guide/command-line.md#command-line),
[Terms](user-guide/terms.md#terms).
