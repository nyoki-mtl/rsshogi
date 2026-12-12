# USI プロトコル（`rsshogi.usi` / USI 局面解析）

`rsshogi.usi` は USI（Universal Shogi Interface）プロトコルの応答を解析し、コマンドを組み立てるモジュールである。
また、`rsshogi.core` には USI の `position` コマンド文字列を検証、分解、正規化する関数群が用意されている。

```python
from rsshogi.core import (
    UsiPositionParts,
    normalize_usi_position,
    parse_usi_position,
    parse_usi_position_parts,
)
from rsshogi.usi import (
    MAX_PLY,
    VALUE_MATE,
    VALUE_MATE_IN_MAX_PLY,
    UsiBestMove,
    UsiBound,
    UsiGoCommand,
    UsiInfo,
    UsiScore,
    move_from_usi,
    parse_bestmove,
    parse_info,
    parse_score,
)
```

---

## 定数と指し手変換（`rsshogi.usi`）

| 定数 / 関数 | 型 / 値 | 説明 |
|---|---|---|
| `MAX_PLY` | `int`（`246`） | 詰みスコア計算の基準となる最大探索手数。 |
| `VALUE_MATE` | `int`（`32000`） | 0 手詰みに対する内部スコア基準値。 |
| `VALUE_MATE_IN_MAX_PLY` | `int`（`31754`） | `VALUE_MATE - MAX_PLY`（詰みスコアと判定する閾値）。 |
| `move_from_usi(usi)` | `(usi: str) -> Move` | USI 指し手文字列を `Move` へ変換する。通常手とパス手（`"0000"`、`"null"`）に加えて、`"resign"`（`Move.MOVE_RESIGN`）、`"win"`（`Move.MOVE_WIN`）、`"none"`（`Move.MOVE_NONE`）も受理する。 |
| `parse_score(tokens, index)` | `(tokens: list[str], index: int) -> tuple[UsiScore, UsiBound, int]` | `tokens[index]` の `cp` または `mate` から解析し、スコア、境界、次に読むインデックスを返す。 |
| `parse_info(line)` | `(line: str) -> UsiInfo` | USI エンジンの `info ...` 出力行を解析する。 |
| `parse_bestmove(line)` | `(line: str) -> UsiBestMove` | USI エンジンの `bestmove ...` 出力行を解析する。 |

> [!NOTE]
> エンジンの `bestmove` 応答には、投了の `"resign"` や入玉宣言勝ちの `"win"` が含まれることがある。
> 応答の行全体は `parse_bestmove(line)`、指し手のトークンだけを受け取った場合は `rsshogi.usi.move_from_usi(usi)` で扱う。

---

## スコアと探索情報の解析（`UsiScore` / `UsiBound` / `UsiInfo`）

### `UsiBound`

探索スコアの境界を表す列挙型（`Enum`）である。
`from_string(text)` は次の文字列を対応する値に変換する。
`to_string()` は対応する文字列を返す。

| 定数 | 値（`value`） | 説明 |
|---|---|---|
| `UsiBound.NONE` | `""` | 境界指定なし。 |
| `UsiBound.UPPER` | `"upperbound"` | 真のスコアはこの値以下。 |
| `UsiBound.LOWER` | `"lowerbound"` | 真のスコアはこの値以上。 |
| `UsiBound.EXACT` | `"exact"` | 正確なスコア。 |

### `UsiScore`

`UsiScore` は `int` の派生型で、評価値または詰みまでの距離を整数で表す。
数値には `int(score)` でアクセスでき、USI 表記は `score.to_string()` で得られる。
自分が詰ます場合の距離は `VALUE_MATE - int(score)`、自分が詰まされる場合は `VALUE_MATE + int(score)` である。

| メソッド | 戻り値 | 説明 |
|---|---|---|
| `is_mate_score()` | `bool` | `VALUE_MATE_IN_MAX_PLY` 以上のスコアかを判定する。 |
| `is_mated_score()` | `bool` | `-VALUE_MATE_IN_MAX_PLY` 以下のスコアかを判定する。 |
| `mate_in_ply()` | `int \| None` | 詰ますまでの距離。該当しない場合は `None`。 |
| `mated_in_ply()` | `int \| None` | 詰まされるまでの距離。該当しない場合は `None`。 |
| `to_string()` | `str` | `"cp 85"`、`"mate -3"`、`"mate +"` などの USI 表記を返す。 |

`mate +` と `mate -` はそれぞれ `32000` と `-32000` で表す。
`mate 0` も `32000` に対応するため、再出力では `mate +` になる。

### `UsiInfo`

```python
UsiInfo.parse(line: str) -> UsiInfo
parse_info(line: str) -> UsiInfo
```

USI エンジンが出力する `info` 行の各項目を保持するイミュータブルなデータクラスである。
`score` には評価値が指定されたときだけ `UsiScore` が入る。

| プロパティ | 型 | 説明 |
|---|---|---|
| `depth` | `int \| None` | 基本探索深さ（`depth`）。 |
| `seldepth` | `int \| None` | 選択探索深さ（`seldepth`）。 |
| `time` | `int \| None` | 探索経過時間（ミリ秒、`time`）。 |
| `nodes` | `int \| None` | 探索ノード数（`nodes`）。 |
| `nps` | `int \| None` | 1 秒あたりの探索ノード数（`nps`）。 |
| `hashfull` | `int \| None` | 置換表の使用率（千分率、`hashfull`）。 |
| `multipv` | `int \| None` | MultiPV の順位番号（`multipv`）。 |
| `score` | `UsiScore \| None` | 評価値または詰みまでの距離を表すスコア。 |
| `bound` | `UsiBound` | `lowerbound` / `upperbound` の区分（指定がない場合は `UsiBound.NONE`）。 |
| `pv` | `tuple[Move, ...] \| None` | 読み筋（Principal Variation）の指し手タプル。 |
| `string` | `str \| None` | `info string ...` の文字列メッセージ。 |

```python
from rsshogi.usi import UsiBound, parse_info

info = parse_info(
    "info depth 18 seldepth 26 time 450 nodes 890000 nps 1977777 hashfull 310 "
    "multipv 1 score cp 145 lowerbound pv 7g7f 3c3d 2g2f"
)
assert info.depth == 18
assert info.score == 145
assert info.score is not None and info.score.to_string() == "cp 145"
assert info.bound is UsiBound.LOWER
assert info.pv is not None
assert [m.to_usi() for m in info.pv] == ["7g7f", "3c3d", "2g2f"]
```

---

## `UsiBestMove` と `UsiGoCommand`

### `UsiBestMove`

```python
UsiBestMove(bestmove: Move, ponder: Move | None = None) -> UsiBestMove
UsiBestMove.parse(line: str) -> UsiBestMove
parse_bestmove(line: str) -> UsiBestMove
```

エンジンの `bestmove` 応答行を表すイミュータブルなデータクラスである。

| プロパティ / メソッド | 型 | 説明 |
|---|---|---|
| `bestmove` | `Move` | 最善手（投了時は `Move.MOVE_RESIGN`、入玉宣言時は `Move.MOVE_WIN`）。 |
| `ponder` | `Move \| None` | 予想応手（指定がない場合は `None`）。 |
| `to_string()` | `str` | `"bestmove 7g7f ponder 3c3d"` 形式の USI 文字列を返す。 |

### `UsiGoCommand`

```python
UsiGoCommand(
    searchmoves: tuple[Move, ...] = (),
    ponder: bool = False,
    btime: int | None = None,
    wtime: int | None = None,
    binc: int | None = None,
    winc: int | None = None,
    byoyomi: int | None = None,
    infinite: bool = False,
    nodes: int | None = None,
    depth: int | None = None,
    movetime: int | None = None,
) -> UsiGoCommand
```

エンジンへ送信する `go` コマンドを組み立てるイミュータブルなデータクラスである。
`btime` と `wtime` は残り時間、`binc` と `winc` は加算時間、`byoyomi` は秒読み、`movetime` は探索時間を表す。いずれも単位はミリ秒である。
`to_string()` が作る文字列は、利用側でエンジンに送信する。

| メソッド | 戻り値 | 説明 |
|---|---|---|
| `to_string()` | `str` | 設定されたフィールドから `"go ..."` コマンド文字列を生成する。 |

```python
from rsshogi.core import Move
from rsshogi.usi import UsiGoCommand, parse_bestmove

cmd = UsiGoCommand(
    searchmoves=(Move.from_usi("7g7f"), Move.from_usi("2g2f")),
    btime=60000,
    wtime=60000,
    byoyomi=10000,
    depth=20,
)
print(cmd.to_string())
# => "go searchmoves 7g7f 2g2f btime 60000 wtime 60000 byoyomi 10000 depth 20"

bm = parse_bestmove("bestmove 7g7f ponder 3c3d")
print(bm.bestmove.to_usi(), bm.ponder.to_usi() if bm.ponder else None)
# => 7g7f 3c3d
```

---

## USI `position` 文字列の解析と正規化（`rsshogi.core`）

USI の `position` コマンド文字列（`"position startpos moves 7g7f 3c3d"` や `"sfen ... moves ..."`）を検証し、初期局面、手順、最終局面に分解する関数群が `rsshogi.core` に用意されている。
先頭の `position` は省略でき、`sfen` を付けず SFEN の 4 フィールドから始めることもできる。
手順中に非合法手や不正なトークンがある場合、または着手で手数の上限を超える場合には `ValueError` を送出する。

| 関数 / クラス | シグネチャ | 説明 |
|---|---|---|
| `parse_usi_position(position)` | `(position: str) -> Board` | 初期局面に手順を適用した `Board` を返す。 |
| `parse_usi_position_parts(position)` | `(position: str) -> UsiPositionParts` | USI `position` 文字列を解析し、初期局面、手順、最終局面をまとめた `UsiPositionParts` を返す。 |
| `normalize_usi_position(position)` | `(position: str) -> str` | 手順を適用した最終局面の SFEN を返す。空文字列、または `moves` トークンのない平手初期局面では `"startpos"` を返す。 |

### `UsiPositionParts`

`parse_usi_position_parts(position)` が返すオブジェクトは以下のプロパティとメソッドを持つ。

| プロパティ / メソッド | 型 | 説明 |
|---|---|---|
| `initial_sfen` | `str` | 開始局面の SFEN 文字列。 |
| `moves` | `list[Move]` | 合法性を検証済みの 16 ビット `Move` のリスト。 |
| `move_usi` | `list[str]` | 各指し手の USI 文字列のリスト。 |
| `final_sfen` | `str` | すべての指し手を適用した後の最終局面の SFEN 文字列。 |
| `to_dict()` | `dict[str, object]` | `initial_sfen`、`moves`、`move_usi`、`final_sfen` の 4 キーを持つ辞書を返す。 |

```python
from rsshogi.core import normalize_usi_position, parse_usi_position_parts

parts = parse_usi_position_parts("startpos moves 7g7f 3c3d")
print(parts.initial_sfen)
# => "lnsgkgsnl/1r5b1/ppppppppp/9/9/9/PPPPPPPPP/1B5R1/LNSGKGSNL b - 1"
print(parts.move_usi)
# => ['7g7f', '3c3d']
print(parts.final_sfen)
# => "lnsgkgsnl/1r5b1/pppppp1pp/6p2/9/2P6/PP1PPPPPP/1B5R1/LNSGKGSNL b - 3"

normalized = normalize_usi_position("startpos moves 7g7f")
assert normalized == "lnsgkgsnl/1r5b1/ppppppppp/9/9/2P6/PP1PPPPPP/1B5R1/LNSGKGSNL w - 2"
```

### `Board` および `Record` との連携

- **盤面への直接適用**：[`Board.set_usi_position(position)`](board.md#局面の初期化と入出力) を使うと、`Board` インスタンスに初期局面と手順を直接反映できる。
- **棋譜オブジェクトとの相互変換**：[`Record.from_usi_position(position, *, allow_special_tokens=False)`](record.md#読み込みクラスメソッド) と [`Record.to_usi_position(*, include_special_tokens=False)`](record.md#書き出しインスタンスメソッド) を使うと、開始局面が `startpos` であったか `sfen ...` であったかを保持したまま `Record` と相互変換できる。
- **探索テレメトリ付き棋譜の生成**：対局実行ループで収集した USI 手順と評価値、ノード数、消費時間から `Record` を作る場合は [`Record.from_usi_main_line(...)`](record.md#recordfrom_usi_main_line-のシグネチャ) を使用する。

## 関連項目

- [盤面管理（`Board`）](board.md)
- [指し手クラス（`Move`）](move.md)
- [棋譜管理（`Record`）](record.md)
