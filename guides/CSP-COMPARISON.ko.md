[繁體中文](./CSP-COMPARISON.md) · [日本語](./CSP-COMPARISON.ja.md) · [简体中文](./CSP-COMPARISON.zh-CN.md) · **한국어** · [English](./CSP-COMPARISON.en.md)

# CSP와 기능 비교

[Irism](../README.ko.md) · [태블릿 작동 확인](./PEN-RESULTS.ko.md)

Windows에서 일러스트를 그리는 작업을 기준으로 비교했습니다. 실제로 쓸 수 있는 레이어 수는 메모리와 그림에 따라 달라집니다. 원본을 보관하고 납품에 쓸 프로그램에서 사본을 다시 열어 보세요.

| 항목 | Irism 0.1.1 | CLIP STUDIO PAINT PRO / EX |
|---|---|---|
| 지원 환경 | Windows x64 | [Windows, macOS, iPad, Android 등][csp-1] |
| 레이어 한도 | 페이지당 2,048개, 캔버스 최대 9,600만 화소 | [파일당 10,000개][csp-2] |
| 저장과 전달 | 작업 원본은 IRSP. CLIP과 레이어가 있는 PSD/PSB를 읽고 쓸 수 있음. 일부 특수 레이어는 병합 또는 래스터화 | [작업 원본은 CLIP. 레이어를 유지한 PSD/PSB로 복제 저장][csp-3] |
| 브러시 | 레이어로 브러시 끝 모양 제작. 직접 만든 브러시와 세트 내보내기. 일부 SUT/ABR은 필기감이 달라짐 | [SUT, ABR 가져오기 및 SUT, SUTG 내보내기][csp-4] |
| 벡터 선화 | 선 집기, 선폭 수정, 부분 지우기. SVG 입출력 미지원 | [제어점, 선 집기, 선폭 수정, SVG 입출력][csp-5] |
| 채우기 | 편집 레이어, 참조 레이어, 표시 중인 레이어 중 선택. 에워싸고 칠하기와 올가미 채우기 | [편집 레이어 및 다른 레이어 참조, 에워싸고 칠하기, 빈틈 칠하기][csp-6] |
| 픽셀 유동화 | 편집 가능한 여러 래스터 레이어를 함께 변형. 마스크 연동 선택 가능 | [여러 레이어의 픽셀 유동화와 레이어 마스크 변형][csp-7] |
| 색 선택 | HSV, HSL, RGB, OKLCH. 광원색과 환경색에 맞춘 다섯 가지 색 제안 | [컬러 서클, 컬러 슬라이더, 중간색, 근사색][csp-8] |
| 마무리 | RGB 채널별 톤 커브, 그라데이션 맵, ICC 미리 보기. 인쇄 교정본과의 비교는 미실시 | [톤 커브, 그라데이션 맵, 컬러 프로파일 미리 보기][csp-9] |
| 여러 창 | 보기 전용 창을 따로 열어 배율과 회전을 독립적으로 조절 | [여러 창에서 같은 캔버스의 변경 사항을 함께 확인][csp-10] |

[csp-1]: https://www.clipstudio.net/en/dl/system/
[csp-2]: https://www.clipstudio.net/en/animation/tools-techniques/
[csp-3]: https://help.clip-studio.com/en-us/manual_en/210_file/Save_file.htm
[csp-4]: https://help.clip-studio.com/en-us/manual_en/150_tools/Importing_and_exporting_tools.htm
[csp-5]: https://help.clip-studio.com/en-us/manual_en/180_layers/Vector_layers.htm
[csp-6]: https://help.clip-studio.com/en-us/manual_en/420_fill/Fill_Tool.htm
[csp-7]: https://www.clipstudio.net/en/dl/release_note/v2/
[csp-8]: https://www.clipstudio.net/en/functional_list/
[csp-9]: https://help.clip-studio.com/en-us/manual_en/210_file/Preview_of_color_profile.htm
[csp-10]: https://help.clip-studio.com/en-us/manual_en/270_canvas/Canvas_window.htm
