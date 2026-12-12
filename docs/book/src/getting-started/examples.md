# 実践レシピ集

Python で対局を進める、候補手を試す、棋譜を変換するといった操作を例にします。
局面の作成と着手から試す場合は [クイックスタート](quickstart.md)から始めてください。

## 対局のシミュレーションと終局判定

合法手をランダムに選び、指し手が尽きるか千日手が成立した時点で終了します。
いずれも起きなければ、200 手で打ち切る例です。

```python
import random
from rsshogi.core import Board

board = Board()
rng = random.Random(0)

for _ in range(200):
    moves = board.legal_moves()
    if not moves:
        break
    board.apply_move(rng.choice(moves))
    if board.is_repetition():
        break

if board.is_repetition():
    outcome = {
        "rep_draw": "千日手",
        "rep_win": "連続王手の千日手で手番側の勝ち",
        "rep_lose": "連続王手の千日手で手番側の負け",
    }
    print(outcome[board.repetition_state().to_usi()])
elif board.is_mated():
    winner = "先手" if board.turn.is_white() else "後手"
    reason = "詰み" if board.is_in_check() else "合法手なし"
    print(f"{board.game_ply - 1} 手で{winner}の勝ち（{reason}）")
else:
    print(f"{board.game_ply - 1} 手で打ち切り")
```

`game_ply` は SFEN の手数欄です。
平手の初期局面では `1` なので、この例の経過手数は `game_ply - 1` です。
任意の SFEN から開始した場合は開始時の `game_ply` を引きます。

`is_repetition()` の既定値 `threshold=3` は、現在の局面と一致する過去の局面が少なくとも 3 回あるかを調べます。
千日手成立後は `repetition_state()` で通常の千日手と連続王手による勝敗を区別できます。
このメソッドは持ち駒の優劣など、終局を意味しない状態も返します。

## 1 手先読み探索（apply と undo の対称操作）

候補の指し手を一つ適用し、相手の応手の数を数えます。
次の候補を調べる前に取り消すと、同じ局面を使い回せます。

```python
from rsshogi.core import Board

board = Board()

for move in board.legal_moves():
    board.apply_move(move)
    try:
        reply_count = len(board.legal_moves())
        print(f"{move.to_usi()}: 相手の応手 {reply_count} 通り")
    finally:
        board.undo_move(move)
```

## `Move`（16-bit）と `Move32`（32-bit）の使い分け

棋譜や定跡などで指し手を保持する場合は `Move` を、着手後の駒種や色も必要な場合は `Move32` を使います。

| 型 | 保持する情報 | 主な用途 |
|---|---|---|
| `Move` | 移動元、移動先、成りフラグ、駒打ちフラグ（16 bit）。 | 合法手リスト（`legal_moves()`）、定跡、棋譜の指し手、Policy ラベル変換。 |
| `Move32` | `Move` の全情報 + 移動後の色付き駒（32 bit）。 | `to_csa()` のように駒名を必要とする出力、`last_move()` の履歴参照、高速な `apply_move32` / `undo_move32`。 |

```python
from rsshogi.core import Board

board = Board()

# 指し手を適用する前の盤面から、着手後の駒情報を補う
mv16 = board.legal_moves()[0]
mv32 = board.move32_from_move(mv16)

print(mv16.to_usi())  # "7g7f" など
print(mv32.to_csa())  # "+7776FU" など（Move32 は駒種を持つため盤面なしで CSA 出力可能）

# Move32 から Move への変換は上位ビットを落とすだけで盤面を必要としない
assert mv32.to_move() == mv16
```

## 棋譜の一括変換と局面抽出

`kifu/` にある KIF を読み、同名の CSA に変換します。
続いて、本譜を最大 20 手進めた局面を SFEN で出力します。

```python
from pathlib import Path
from rsshogi.core import Board
from rsshogi.record import Record

kif_dir = Path("kifu")

for kif_path in kif_dir.glob("*.kif"):
    try:
        # UTF-8 の .kif を読む場合は encoding="utf-8" を指定する
        record = Record.from_kif_file(str(kif_path))
        record.write_csa(str(kif_path.with_suffix(".csa")))
    except (OSError, ValueError) as err:
        print(f"{kif_path.name}: 入出力または変換に失敗 ({err})")
        continue

    board = Board(sfen=record.init_position_sfen)
    moves = record.moves[:20]
    for entry in moves:
        board.apply_move(entry.move)
    print(f"{kif_path.name} (再生 {len(moves)} 手): {board.to_sfen()}")
```

本譜の全局面を記録する場合は、初期局面の SFEN を控え、`record.moves` の各着手後にも `board.to_sfen()` を呼びます。

## ビットボードと持ち駒による局面分析

盤上の駒は `iter_pieces()` で列挙できます。
`pieces_for()` で駒種と先後を指定すると、該当するマスの集合を `Bitboard` として取得できます。
持ち駒は `hand_counts()` で駒種ごとに数えられます。

```python
from rsshogi.core import Board
from rsshogi.types import Color, PieceType

board = Board()
board.apply_usi("7g7f")
board.apply_usi("3c3d")
board.apply_usi("8h2b+")

# 盤上のすべての駒を (Square, Piece) のリストとして取得
for sq, piece in board.iter_pieces():
    if piece.piece_type == PieceType.HORSE:
        print(f"馬の位置: {sq.to_usi()}")  # "2b"

# ビットボードで先手の歩の枚数と位置を取得
black_pawns = board.pieces_for(PieceType.PAWN, Color.BLACK)
print(f"先手の盤上の歩: {black_pawns.count()} 枚")

# 駒を表す英字をキーにして持ち駒の枚数を取り出す
counts = board.hand_counts(Color.BLACK)
print(f"先手の持ち駒の角: {counts['B']} 枚")  # 1 枚
```

## 違法手の事前検査と例外処理

外部入力を USI の文字列として受け取る場合は、`apply_usi()` で解析と適用を行えます。
解析できない文字列や適用できない指し手は `ValueError` になります。
すでに `Move` に変換した指し手の合法性は、`is_legal_move()` で事前に照会できます。

```python
from rsshogi.core import Board, Move

board = Board()

# 方法 1：Move オブジェクトに変換して合法性を事前検査する
candidate = Move.from_usi("7g7f")
if board.is_legal_move(candidate):
    board.apply_move(candidate)

# 方法 2：apply_usi で構文エラーや非合法手をまとめて ValueError として捕捉する
try:
    board.apply_usi("9a9b")
except ValueError as err:
    print(f"適用できない指し手: {err}")
```

## リポジトリ同梱のサンプルスクリプト

公開リポジトリのチェックアウトから、次のサンプルを実行できます。

- Rust で SFEN の往復を試すには `cargo run -p rsshogi --example sfen_roundtrip` を実行します。
- Python で着手と取り消しを試すには `rsshogi` をインストールした環境で `python examples/python/push_pop.py` を実行します。
