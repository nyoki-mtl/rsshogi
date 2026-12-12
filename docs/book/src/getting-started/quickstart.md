# クイックスタート

[インストール](installation.md)を済ませたら、平手の局面を作り、着手、取り消し、合法手の列挙を試します。
Python を使う場合は、最後に棋譜の読み込みと再生も試せます。

## 1. 局面を作成する

SFEN は盤面、手番、持ち駒、手数を表す文字列です。
平手の初期局面を作る関数と、同じ局面を SFEN から読み込む方法を示します。

### Python

```python
from rsshogi.core import Board

# 平手初期局面で初期化
board = Board()

# 同じ局面を SFEN から読み込む
from_sfen = Board(sfen=board.to_sfen())
assert from_sfen.to_sfen() == board.to_sfen()
```

### Rust

どちらの関数も、初期局面を履歴の起点として設定します。
`init_stack()` は、現在の盤面から改めて履歴を始めたい場合に使います。

```rust
use rsshogi::board;

let pos = board::hirate_position();

let from_sfen = board::position_from_sfen(board::STARTPOS_SFEN).unwrap();
assert_eq!(from_sfen.to_sfen(None), pos.to_sfen(None));
```

## 2. 指し手を適用して取り消す

USI で `"7g7f"` は７七から７六への移動、`"8h2b+"` は８八から２二への移動と成り、`"P*5e"` は５五への歩打ちを表します。
以下の例では先手７六歩、後手３四歩を適用し、最後の指し手から順に取り消します。

### Python

```python
from rsshogi.core import Board

board = Board()

# USI 文字列で指し手を適用
board.apply_usi("7g7f")
board.apply_usi("3c3d")
print(board.to_sfen())
# => lnsgkgsnl/1r5b1/pppppp1pp/6p2/9/2P6/PP1PPPPPP/1B5R1/LNSGKGSNL b - 3

# 履歴から直前の指し手（Move32）を取得し、逆順に取り消す
for _ in range(2):
    last_move = board.last_move()
    assert last_move is not None
    board.undo_move32(last_move)
assert board.to_sfen() == Board().to_sfen()
```

### Rust

`move32_from_usi()` は現在の盤面で駒情報を補って指し手を組み立てます。
読み取った指し手を適用するには、合法性と手数上限を検査する `try_apply_move32()` を使います。

```rust
use rsshogi::board;

let mut pos = board::hirate_position();
let initial = pos.to_sfen(None);

let mv1 = pos.move32_from_usi("7g7f").unwrap();
pos.try_apply_move32(mv1).unwrap();
let mv2 = pos.move32_from_usi("3c3d").unwrap();
pos.try_apply_move32(mv2).unwrap();

// 直前の手を逆順に取り消す
pos.undo_move32(mv2).unwrap();
pos.undo_move32(mv1).unwrap();
assert_eq!(pos.to_sfen(None), initial);
```

## 3. 合法手を列挙する

Python の `board.legal_moves()` は、不成を含む全合法手を `list[Move]` として返します。
Rust の `LegalAll` に相当します。

### Python

```python
from rsshogi.core import Board

board = Board()

# 合法手をすべて取得（平手初期局面では 30 手）
moves = board.legal_moves()
print(len(moves))  # 30

for move in moves[:5]:
    print(move.to_usi())

# 最初の合法手を適用
if moves:
    board.apply_move(moves[0])
```

### Rust

Rust では固定容量の `MoveList` に合法手を格納できます。
棋譜処理などで全合法手が必要なら `generate_legal_all()`（または `generate_moves::<LegalAll>()`）を使います。
探索用に一部の不成を省く場合は `generate_moves::<Legal>()` を選べます。

```rust
use rsshogi::board::{self, MoveList};
use rsshogi::movegen::generate_legal_all;

let pos = board::hirate_position();
let mut list = MoveList::new();
generate_legal_all(&pos, &mut list);
assert_eq!(list.len(), 30);
```

## 4. 局面の状態を判定する

`is_mated()` は手番側に合法手があるかどうかを調べ、合法手がなければ `True` を返します。
王手がかかった局面の詰みを判定するには、`is_in_check()` も確認します。
千日手判定には、着手によって保持した局面履歴が必要です。
SFEN から読み込んだ局面の履歴は、読み込んだ時点から始まります。

```python
from rsshogi.core import Board
from rsshogi.types import Color

board = Board()

# 手番（Color.BLACK または Color.WHITE）と SFEN の手数欄
print(board.turn == Color.BLACK)  # True
print(board.game_ply)            # 1

# 王手・詰み・千日手の判定
if board.is_in_check():
    print("王手がかかっている")
if board.is_in_check() and board.is_mated():
    print("詰み")
if board.is_repetition():
    print(f"千日手状態: {board.repetition_state().to_usi()}")

# 1 手で詰ます指し手を探す
mate_move = board.solve_mate_in_one()
```

詰ます指し手が見つかれば `Move32`、見つからなければ `None` が返ります。

## 5. マス目と持ち駒を参照する

`Square` で盤上のマスを、`Color` で持ち駒を調べる側を指定します。

```python
from rsshogi.core import Board
from rsshogi.types import Color, PieceType, Square

board = Board()

# 7七（USI 表記 "7g"）の駒を参照
sq = Square.from_usi("7g")
piece = board.piece_on(sq)
print(piece.piece_type == PieceType.PAWN)  # True

# 先手の持ち駒の歩の枚数を取得
hand = board.hand(Color.BLACK)
print(hand.count(PieceType.PAWN))  # 0
```

## 6. 棋譜を読み書きして再生する

`Record` に KIF を読み込み、初期局面と本譜の指し手から対局を再生します。
同じデータから CSA や JKF の文字列も生成できます。

```python
from rsshogi.core import Board
from rsshogi.record import Record

kif_text = """\
手合割：平手
先手：先手太郎
後手：後手次郎
手数----指手---------消費時間--
   1 ７六歩(77)
   2 ３四歩(33)
   3 投了
まで2手で後手の勝ち
"""

record = Record.from_kif_str(kif_text)
print(record.metadata.black_player)  # 先手太郎
print(record.result.name)            # WHITE_WIN

# 初期局面から本譜の指し手を順に再生
board = Board(sfen=record.init_position_sfen)
for entry in record.moves:
    board.apply_move(entry.move)
print(board.to_sfen())

# 別の棋譜フォーマットへ変換
csa_text = record.to_csa()
jkf_json = record.to_jkf()
```

ファイルから読み込む場合は `Record.from_kif_file("game.kif")`、ファイルへ書き出す場合は `record.write_csa("game.csa")` を使います。
KIF の読み込みでは `.kif` を Shift_JIS、`.kifu` を UTF-8 として扱い、`encoding="utf-8"` のように明示的な指定もできます。

## 次のステップ

- [実践レシピ集](examples.md)：対局シミュレーション、探索、一括変換、エラー処理のパターン。
- [Python API リファレンス](../python/index.md)：全クラスと関数の詳細な仕様。
- [データモデルとフォーマット仕様](../reference/formats/index.md)：各棋譜・定跡・学習バイナリのフォーマット仕様。
