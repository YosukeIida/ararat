# サイドバーを重ねたときにページの位置を保つ理由

[English](research.md) · [仕様](spec.ja.md) · [照合記録](../../docs/mock-parity.ja.md#ページ別の照合結果)

2026年12月14日にオーナーがdesignの推奨を採用し，3件とも決定した．

| 決定 | 根拠 |
|---|---|
| SQ-1・ブラウザとページの全画面表示に入るときにEsc長押しの案内を出す | U20のB-Fullscreenではページだけに案内がある．エンジンは両方で案内を出す．[左端での再表示](mock/index.html#FullEdge)ではサイドバーだけが動くので，案内を再掲しない． |
| SQ-2・スペースのLookを保つ | B-Floatingの灰色では，開いたスペースの色が消える．[Lookを指定した例](mock/index.html#Floating)と[未指定の暗色の例](mock/index.html#NightFloat)を比較できる． |
| SQ-3・ドックの上に12pt空ける | U20では高さ900ptの窓の上端から856ptの位置に高さ32ptのボタンがあり，下に12pt残る．[SidebarState.swift](../../macos/Sources/AraratUI/SidebarState.swift)はドックに32＋9ptを確保するため，フッターの下端から窓の下端までが53ptになる．[寸法の対応](../../docs/research/mock-values.json)に測定箇所がある． |

[アーキテクチャ第7節](../../docs/architecture.ja.md)に従い，非アクティブな窓でも色を保ち，ペインの分割方向を1つにそろえる．再試行中も警告を残す．成功すると警告が消えるので，U20の成功通知は省く．

モックは[AのSQ-3とSQ-5](../001-sidebar/spec.ja.md)に従い，173pt未満で2列，173pt以上228pt未満で3列，228pt以上で4列とし，塗りの濃さを8%に保つ．

[WorkspaceSession.swift](../../macos/Sources/AraratKit/WorkspaceSession.swift)が再試行するのはタブごとの履歴ファイルの削除である．FR-008の警告を閉じると，失敗した依頼のIDを控え，そのプロファイルを`announcedProfiles`から除く．同じIDの再試行が失敗しても読み上げない．新しいIDの依頼が失敗すると，[SidebarView.swift](../../macos/Sources/AraratUI/SidebarView.swift)が警告を再表示する．同じプロファイルの窓のうち最初の1つだけが読み上げを要求する．表示中の失敗は同じ警告にまとめる．[警告を閉じた後のテスト](../../macos/Tests/AraratUITests/HistoryFailureTests.swift)で再表示の条件を確認できる．

背景に描いたHistoryの検索結果だけでは削除の成否は分からない．
