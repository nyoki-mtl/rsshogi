# 1.7.6 の変更内容

Python の定跡照会と SFEN 出力を拡張し、棋譜、定跡、基本型の不具合を修正する。
既存の呼び出し方と正常なファイルの保存形式を維持する。

## Python で追加された操作

`NativeBook.get_with_flipped(board)` は直接一致を先に探し、見つからない場合は盤面を 180 度回転して先後を交換した局面を調べる。
反転した局面で見つかった候補手は、照会元の局面に合わせて返る。
定跡の直接照会と使い分ける例は [定跡の参照](../python/book.md) を参照。

局面を手数に依存しないキーとして使う場合は、`Board.to_sfen(include_ply=False)` で末尾の手数を省略できる。

```python
from rsshogi.core import Board

board = Board()
assert board.to_sfen().rsplit(" ", 1)[0] == board.to_sfen(include_ply=False)
```

## 入力検査と失敗時の挙動

棋譜の読み込み、出力、編集で手数の上限を超える着手はエラーになる。
USI の局面コマンドは `position` の直後にタブを使える。
不正な分岐への移動に失敗した場合は、編集位置と本譜を保つ。

SBK は表現範囲を超える整数やフィールド番号を拒否する。
同じ state に ID フィールドが複数ある場合は、読み出し時と同様に最後の値で索引を作る。

Python では盤外升を `"none"` として往復でき、回転や反転でも `Square.NONE` が保たれる。
`Bitboard.EMPTY`、`Bitboard.ALL`、`Hand.ZERO` を変更しても後から取得する値には波及しない。
持駒の枚数やビットボードに指定した升が範囲外であれば `ValueError` が返る。
詳しくは [基本型](../python/types.md) を参照。

`UsiScore.to_string()` は手数不明の詰みを `mate +` として返す。
整数表現で同じ値になる `mate 0` も、再出力すると `mate +` になる。
詳しくは [USI プロトコル](../python/usi.md) を参照。

## 入玉宣言の判定

敵陣の駒数が規則上の必要枚数に達しない場合は、持点の計算を省く。
点数の計算方法と宣言条件は従来どおりである。

## AVX2 版のビルド

`rsshogi-avx2` では Python バインディングと Rust 本体の両方で AVX2 を有効にする。
利用できる CPU とインストール方法は [インストール](installation.md#avx2-最適化版x86_64-cpu-向け) を参照。
