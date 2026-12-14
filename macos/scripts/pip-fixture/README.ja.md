# ピクチャーインピクチャー（PiP）のテスト用動画

FFmpegのテストパターンと正弦波から40秒の動画を再生成するには，このディレクトリで次のコマンドを実行する．

```sh
ffmpeg -nostdin -v error \
  -f lavfi -i 'testsrc2=size=160x90:rate=5:duration=40' \
  -f lavfi -i 'sine=frequency=330:sample_rate=48000:duration=40' \
  -ac 2 -c:v libvpx-vp9 -b:v 24k -c:a vorbis -strict experimental clip.webm
```

同じゲスト環境で比較するため，同じテストパターンから映像のみの動画も生成する．

```sh
ffmpeg -nostdin -v error \
  -f lavfi -i 'testsrc2=size=160x90:rate=5:duration=40' \
  -an -c:v libvpx-vp9 -b:v 24k video-only.webm
```

画面テストでは`ARARAT_PIP_VARIANT`に`av`または`video-only`を指定する．最初のクリックでインライン再生を開始する．2秒間インライン再生してから，クリックで新しいタブを前面に開く．

映像のみの場合は，テスト専用のプロファイルで「Automatic picture-in-picture」を「Allow」に設定する．PiPの開始と終了がともに0回であることを確認する．

音声付きの場合は，既定の「Ask」のままテストする．まず，タブを選択したまま別のウィンドウで再生中のウィンドウを覆う．次に，プライベートウィンドウでテスト用動画を再生し，別のタブを前面に開く．どちらの操作でも，操作前に音声が出ていることを確認する．前者ではページが非表示になってから，後者ではプライベートウィンドウでタブの切り替えが完了してから，6秒間はPiPが開始しないことを確認する．

続いて「Ask」のまま通常のウィンドウで音声を再生中のタブから別のタブに切り替える．元のタブを離れたときにPiPが1回開始し，戻ったときに1回終了することを確認する．

どちらの動画でも手動でPiPを開始し，映像が動くこと，再生コントロール，「Next track」「Skip Ad」「Live Caption」の各ボタンを確認する．同じウィンドウを最小化してから復元する．再生コントロールが隠れた後にウィンドウ中央の映像部分を複数回撮影し，復元のクリックから10秒以内に画像の変化を確認する．「Back to Tab」でキーボードの入力先をPiPを開いたタブに戻す．最後にDocument PiPウィンドウを開いて閉じる．
