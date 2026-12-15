# SAZ2 自己対局教師データ（`rsshogi.sazpack`）

`rsshogi.sazpack` は SAZ2 形式（v4 / v5）の自己対局教師データを読み書きするモジュールである。
SAZ2 v4 は各対局の初期局面（32 バイトの `PackedSfen`）、終局結果、終局理由、入玉ルールに加えて、各手番における探索ルート、対局結果、ネットワーク生出力の WDL（勝、分、敗）分布、候補手ごとの Policy 重みと訪問数、詰み手数や残り手数などの探索テレメトリを保持する。
SAZ2 v5 は v4 と同じ対局データに加え、各局面の着手 Q（`SazMoveQ`）をチャンク末尾のセクションに格納する。

未対応の版（v3 以前、v6 以降）や破損したチャンクを読み込んだ場合は `ValueError` を送出する。

```python
from rsshogi.sazpack import (
    SazChunk,
    SazGame,
    SazMoveQ,
    SazPolicyEntry,
    SazPosition,
    SazWdl,
    decode_sazpack,
    decode_sazpack_file,
    decode_sazpack_file_with_move_q,
    decode_sazpack_with_move_q,
    write_sazpack,
    write_sazpack_file,
    write_sazpack_file_with_move_q,
    write_sazpack_with_move_q,
)
```

---

## データクラス

### `SazWdl`

```python
SazWdl(win: int, draw: int, loss: int) -> SazWdl
```

手番側視点での勝ち（`win`）、引き分け（`draw`）、負け（`loss`）の重みを `uint16`（`0..=65535`）で保持するクラスである。
SAZ2 バイナリへ書き出す際、`win + draw + loss == 65535`（量子化スケール合計）を満たす必要がある。

| プロパティ | 型 | 範囲 | 説明 |
|---|---|---|---|
| `win` | `int` | `0..=65535` | 勝利確率の量子化重み。 |
| `draw` | `int` | `0..=65535` | 引き分け確率の量子化重み。 |
| `loss` | `int` | `0..=65535` | 敗北確率の量子化重み。 |

### `SazPolicyEntry`

```python
SazPolicyEntry(
    mv: Move | Move32 | int | str,
    prior: int,
    raw_prior: int,
    visits: int,
    lower: int,
    upper: int,
) -> SazPolicyEntry
```

探索における 1 つの候補手の Policy 重み、訪問数、および結果区間（Outcome Bound）を保持するクラスである。
コンストラクタの `mv` には `Move`、`Move32`、`int`（`0..=65535`）、または USI 文字列を渡すことができ、`mv` プロパティからは正規化された USI 文字列として取得できる。

| プロパティ | 型 | 範囲 / コード | 説明 |
|---|---|---|---|
| `mv` | `str` | USI 文字列 | 候補手の USI 表記（例：`"7g7f"`）。 |
| `prior` | `int` | `0..=65535` | 探索で使用した Policy 重み（同一局面の全候補手の合計が `65535`）。 |
| `raw_prior` | `int` | `0..=65535` | ニューラルネットワークが出力した生の Policy 重み（同一局面の全候補手の合計が `65535`）。 |
| `visits` | `int` | `0..=4294967295` | 探索終了時点の累積訪問数（`uint32`）。 |
| `lower` | `int` | `0`, `1`, `2` | 結果区間の下限コード（`0`：負け、`1`：引き分け、`2`：勝ち）。 |
| `upper` | `int` | `0`, `1`, `2` | 結果区間の上限コード（`0`：負け、`1`：引き分け、`2`：勝ち）。 |

`lower` と `upper` は `lower <= upper` を満たす必要がある。

### `SazPosition`

```python
SazPosition(
    played: Move | Move32 | int | str,
    root_wdl: SazWdl,
    outcome_wdl: SazWdl,
    raw_wdl: SazWdl,
    raw_mate: int,
    raw_moves_left: int,
    plies_left: int,
    requested_visits: int,
    target_weight_milli: int,
    exploration_flags: int,
    policy: Sequence[SazPolicyEntry],
    mate: int | None = None,
) -> SazPosition
```

対局内の 1 局面分の着手と自己対局教師データを保持するクラスである。

| プロパティ | 型 | 範囲 | 説明 |
|---|---|---|---|
| `played` | `str` | USI 文字列 | 実際に選択された着手の USI 文字列（現在局面で合法手である必要がある）。 |
| `root_wdl` | `SazWdl` | 合計 `65535` | 探索完了時のルート WDL 分布。 |
| `outcome_wdl` | `SazWdl` | 合計 `65535` | 対局結果に基づく WDL 分布。 |
| `raw_wdl` | `SazWdl` | 合計 `65535` | ネットワーク出力の生の WDL 分布。 |
| `raw_mate` | `int` | `0..=65535` | ネットワーク出力の詰み指標（`uint16`）。 |
| `raw_moves_left` | `int` | `0..=65535` | ネットワーク出力の予想残り手数（`手数 * 32` 固定小数、`uint16`）。 |
| `plies_left` | `int` | `0..=65535` | 実際の終局までの残り手数（`uint16`）。 |
| `requested_visits` | `int` | `0..=4294967295` | 探索時に要求された目標訪問数（`uint32`）。 |
| `target_weight_milli` | `int` | `0..=65535` | 学習ターゲット重みのミリ単位表現（`1000` が標準重み `1.0`）。 |
| `exploration_flags` | `int` | `0..=255` | 探索モードやノイズ付与状態を表すビットフラグ（`uint8`）。 |
| `mate` | `int \| None` | `-32768..=32767` | 探索で判明した詰み手数（`int16`、未判明時は `None`）。 |
| `policy` | `list[SazPolicyEntry]` | 1 件以上 | 合法な候補手ごとの Policy エントリのリスト（同一手の重複は不可）。 |

### `SazGame`

```python
SazGame(
    stem: str | bytes | bytearray,
    game_result: GameResult | int | str,
    termination_reason: int,
    entering_king_rule: int,
    positions: Sequence[SazPosition],
) -> SazGame
```

1 対局分の SAZ2 データを保持するクラスである。
コンストラクタの `stem` には初期局面の SFEN 文字列、または 32 バイトの `PackedSfen`（`bytes` / `bytearray`）を指定できる。

| プロパティ | 型 | 説明 |
|---|---|---|
| `stem_packed_sfen` | `bytes` | 初期局面の 32 バイト `PackedSfen`。 |
| `game_result` | `GameResult` | 対局結果（[棋譜管理の `GameResult`](record.md#gameresult-と-gameresultinfo) を参照）。 |
| `termination_reason` | `int` | SAZ2 の終局理由コード（下表参照）。 |
| `entering_king_rule` | `int` | SAZ2 の入玉ルールコード（下表参照）。 |
| `positions` | `list[SazPosition]` | 初期局面から着手順に並んだ `SazPosition` のリスト。 |

#### `termination_reason` と `entering_king_rule` のコード一覧

| `termination_reason` | 意味 | `entering_king_rule` | 意味 |
|---:|---|---:|---|
| `0` | 合法手なし（詰みなど） | `0` | 入玉ルールなし |
| `1` | 千日手引き分け | `1` | 24 点法 |
| `2` | 連続王手の千日手による勝ち | `2` | 24 点法（駒落ち対応） |
| `3` | 連続王手の千日手による負け | `3` | 27 点法 |
| `4` | 優等局面による終了 | `4` | 27 点法（駒落ち対応） |
| `5` | 劣等局面による終了 | `5` | トライルール |
| `6` | 入玉宣言勝ち | `6` | 未設定 |
| `7` | 最大手数到達 | - | - |
| `8` | 投了 | - | - |
| `9` | 裁定 | - | - |

投了や裁定を記録する際は、合法手が残る局面でも終局理由を指定できる。
`8` は敗者側が投了した終局を表し、評価値の閾値で手番側（最後に記録された局面の手番）の負けを確定させる自己対局の打ち切りを含む。
`9` は投了を伴わない宣言であり、引き分けを宣言した場合の `game_result` は `GameResult.DRAW_BY_ADJUDICATION` になる。

### `SazMoveQ`

```python
SazMoveQ(
    best_index: int,
    best_q: float,
    played_q: float,
    best_draw: float,
    best_moves_left: float,
) -> SazMoveQ
```

SAZ2 v5 で 1 局面の着手 Q 観測値を保持するクラスである。
浮動小数点値は IEEE 754 `f32` に丸めて保持し、書き出し時に有限値（`NaN`・`±inf` 以外）であることと `best_index < len(position.policy)` を検証する。

| プロパティ | 型 | 説明 |
|---|---|---|
| `best_index` | `int` | 温度なしの選択規則で選ぶ最善手の、`position.policy` 内の 0 始まり添字（`0..=65535`）。 |
| `best_q` | `float` | 最善手の着手直前の探索 Q（根の手番視点の勝率−敗率）。 |
| `played_q` | `float` | 実際に指した手の着手直前の探索 Q（根の手番視点の勝率−敗率）。 |
| `best_draw` | `float` | 最善手の引き分け確率（旧 JSON サイドカーの `best_d` に対応）。 |
| `best_moves_left` | `float` | 最善手を含めた残り手数の探索推定（手数単位の `f32`、旧 JSON サイドカーの `best_m` に対応）。`raw_moves_left` の `手数 * 32` 固定小数とは別物。 |

### `SazChunk`

SAZ2 v4 または v5 チャンクのデコード結果を保持する読み取り専用クラスである。

| プロパティ | 型 | 説明 |
|---|---|---|
| `games` | `list[SazGame]` | チャンク内の対局リスト（参照のたびに新しいリストを返す）。 |
| `move_q` | `list[list[SazMoveQ \| None]] \| None` | v4（着手 Q 未採取）の場合は `None`。v5 の場合は `games[g].positions[p]` に対応する 2 次元リストで、欠測局面は `None` になる。 |

---

## シリアライズとデシリアライズ関数

`write_sazpack` および `write_sazpack_file` は SAZ2 v4 を、`write_sazpack_with_move_q` および `write_sazpack_file_with_move_q` は SAZ2 v5 を書き出す。
書き出し時は WDL 分布と Policy 重みの合計値（`65535`）、および v5 では着手 Q の形状・添字範囲・有限性を検証し、違反がある場合は `ValueError` を送出する。

`decode_sazpack` および `decode_sazpack_file` は **v4 と v5 の双方を受理**する。v5 チャンクでは着手 Q セクションも完全に検証したうえで対局一覧（`list[SazGame]`）のみを返す。着手 Q を取得する場合は `decode_sazpack_with_move_q` または `decode_sazpack_file_with_move_q` を使用する。

`SazGame` に初期局面を SFEN 文字列で渡す場合は構築時に解析するが、32 バイトの `PackedSfen` を渡す場合は長さだけを確認する。
読み書き時に盤面を再生する検証は行わないため、着手の合法性、候補手の重複、勝敗上下限の大小関係、終局結果と終局理由の整合性、着手 Q の値域は利用側で確認する。

| 関数 | シグネチャ | 説明 |
|---|---|---|
| `write_sazpack(games)` | `(games: Sequence[SazGame]) -> bytes` | `SazGame` 列を SAZ2 v4 バイナリへ変換する。 |
| `write_sazpack_file(path, games)` | `(path: PathArg, games: Sequence[SazGame]) -> None` | `SazGame` 列を SAZ2 v4 ファイルへ書き出す。 |
| `decode_sazpack(data)` | `(data: bytes \| bytearray) -> list[SazGame]` | SAZ2 v4 / v5 バイナリから `list[SazGame]` を復元する（v5 の着手 Q は検証のうえ破棄）。 |
| `decode_sazpack_file(path)` | `(path: PathArg) -> list[SazGame]` | SAZ2 v4 / v5 ファイルから `list[SazGame]` を復元する（v5 の着手 Q は検証のうえ破棄）。 |
| `write_sazpack_with_move_q(games, move_q)` | `(games: Sequence[SazGame], move_q: Sequence[Sequence[SazMoveQ \| None]]) -> bytes` | 対局と着手 Q を SAZ2 v5 バイナリへ変換する。 |
| `write_sazpack_file_with_move_q(path, games, move_q)` | `(path: PathArg, games: Sequence[SazGame], move_q: Sequence[Sequence[SazMoveQ \| None]]) -> None` | 対局と着手 Q を SAZ2 v5 ファイルへ書き出す。 |
| `decode_sazpack_with_move_q(data)` | `(data: bytes \| bytearray) -> SazChunk` | SAZ2 v4 / v5 バイナリから `SazChunk`（対局と着手 Q）を復元する。 |
| `decode_sazpack_file_with_move_q(path)` | `(path: PathArg) -> SazChunk` | SAZ2 v4 / v5 ファイルから `SazChunk`（対局と着手 Q）を復元する。 |

```python
from rsshogi.record import GameResult
from rsshogi.sazpack import (
    SazGame,
    SazMoveQ,
    SazPolicyEntry,
    SazPosition,
    SazWdl,
    decode_sazpack_with_move_q,
    write_sazpack_with_move_q,
)

wdl = SazWdl(win=40000, draw=5535, loss=20000)
policy = [
    SazPolicyEntry("7g7f", prior=45000, raw_prior=42000, visits=120, lower=0, upper=2),
    SazPolicyEntry("2g2f", prior=20535, raw_prior=23535, visits=80, lower=0, upper=2),
]
position = SazPosition(
    played="7g7f",
    root_wdl=wdl,
    outcome_wdl=SazWdl(0, 65535, 0),
    raw_wdl=wdl,
    raw_mate=0,
    raw_moves_left=80,
    plies_left=1,
    requested_visits=200,
    target_weight_milli=1000,
    exploration_flags=1,
    policy=policy,
    mate=None,
)
game = SazGame(
    stem="lnsgkgsnl/1r5b1/ppppppppp/9/9/9/PPPPPPPPP/1B5R1/LNSGKGSNL b - 1",
    game_result=GameResult.DRAW_BY_ADJUDICATION,
    termination_reason=9,
    entering_king_rule=3,
    positions=[position],
)
move_q = [[SazMoveQ(best_index=0, best_q=0.15, played_q=0.15, best_draw=0.08, best_moves_left=75.0)]]

blob = write_sazpack_with_move_q([game], move_q)
chunk = decode_sazpack_with_move_q(blob)
assert chunk.games[0].positions[0].played == "7g7f"
assert chunk.move_q is not None
assert chunk.move_q[0][0] is not None
assert chunk.move_q[0][0].best_index == 0
```

## 関連項目

- [SAZ2 バイナリ仕様](../reference/sazpack.md)
- [Policy ラベル変換（`rsshogi.policy`）](policy.md)
- [盤面管理（`Board`）](board.md)
- [棋譜管理（`Record` / `GameResult`）](record.md)
- [棋譜フォーマット一覧](../reference/formats/index.md)
