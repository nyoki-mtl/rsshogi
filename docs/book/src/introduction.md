# rsshogi マニュアル

rsshogi は、将棋の局面を扱う Rust ライブラリと Python パッケージです。
局面の作成、合法手の列挙、指し手の適用と取り消しに使えます。
棋譜や定跡の入出力、学習データへの変換も扱います。

## 最初の指し手を指す

[インストール](getting-started/installation.md)を済ませた Python 環境で、平手の初期局面を作り、先手の７六歩を適用します。
`"7g7f"` は、移動元の７七と移動先の７六を USI で並べた表記です。

```python
from rsshogi.core import Board

board = Board()
board.apply_usi("7g7f")
print(board.to_sfen())
# lnsgkgsnl/1r5b1/ppppppppp/9/9/2P6/PP1PPPPPP/1B5R1/LNSGKGSNL w - 2
```

SFEN は盤面、手番、持ち駒、手数を表す文字列です。
この例では着手後に後手番（`w`）になり、手数欄が `2` になります。
[クイックスタート](getting-started/quickstart.md)では、同じ操作を Python と Rust で試せます。

## 目的に合わせて読む

| 目的 | 参照先 |
|---|---|
| 局面を作り、指し手を進める | [クイックスタート](getting-started/quickstart.md) |
| 対局を進める、棋譜をまとめて処理する | [実践レシピ集](getting-started/examples.md) |
| Python のクラスやメソッドを調べる | [Python API リファレンス](python/index.md) |
| Rust の機能を選ぶ | [Rust の機能とクレート構成](architecture.md) · [Rust API リファレンス](https://docs.rs/rsshogi) |
| 棋譜、定跡、学習データの形式と変換方法を調べる | [フォーマット総覧](reference/formats/index.md) |
| ビットボード、局面履歴、手生成の実装を調べる | [内部設計とアルゴリズム](internals/index.md) |

rsshogi は MIT ライセンスで公開されています。 [GitHub](https://github.com/nyoki-mtl/rsshogi) · [crates.io](https://crates.io/crates/rsshogi) · [PyPI](https://pypi.org/project/rsshogi/)
