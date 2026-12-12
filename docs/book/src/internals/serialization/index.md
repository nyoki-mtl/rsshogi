# シリアライズとビット圧縮

SFEN は盤面、手番、持ち駒、手数を文字列で表す。
`PackedSfen` と `HuffmanCodedPos` は、盤面、手番、持ち駒をそれぞれ 32 バイトに収める固定長形式である。
両形式の Rust API は Cargo の `position-serialization` feature で利用できる。

| 形式 | 主な用途 | 手数 |
| :--- | :--- | :--- |
| SFEN | USI 通信、局面の表示、テストケース | 省略可能 |
| `PackedSfen` | やねうら王系の教師データや定跡の局面フィールド | 形式外 |
| `HuffmanCodedPos` | Apery や dlshogi 系の教師データの局面フィールド | 形式外 |

## SFEN の読み書き

```text
lnsgkgsnl/1r5b1/ppppppppp/9/9/9/PPPPPPPPP/1B5R1/LNSGKGSNL b - 1
```

`board::parse_sfen` は空白でフィールドを分け、盤面、手番、持ち駒、手数を `PositionState` に格納する。
盤面は一段目から九段目まで、各段では 9 筋から 1 筋へ読む。
数字は連続する空きマス、`+` は直後の駒の成りを表し、大文字が先手、小文字が後手を表す。
手番には `b` または `w` を指定する。
持ち駒がなければ `-`、同じ駒種を複数枚持つ場合は `2P` のように枚数を駒文字の前に置く。パーサが検査する枚数の上限は `Hand` のフィールド幅で決まる。
手数は `u16` の範囲で、省略時は `0` になる。

`Position::to_sfen(None)` は現在の手数を出力する。
`Some(n)` を渡すと、非負なら指定した手数を出力し、負なら手数フィールドを省略する。
持ち駒は先手、後手の順に、各陣営内では飛、角、金、銀、桂、香、歩の順に並ぶ。

## 現在の局面を取り込む境界

`PositionState` は `BoardArray`、両者の `Hand`、手番 `Color`、手数 `Ply` を保持する。
`Position::from_sfen` と `set_sfen` はこの状態を取り込み、ビットボードと玉位置を再構築して、キーと戦術キャッシュを持つ履歴の起点を作る。
構造体を直接編集して取り込む場合は、`try_set_position_state` が駒値と持ち駒のビット表現を検査する。
二歩や行き所のない駒など、局面の妥当性を調べるには `validation` feature の `Position::validate` を使う。

バイナリ形式では、それぞれのデコーダが玉の座標、駒の符号、総駒数を確認してから盤面と持ち駒を局面へ反映する。
`set_packed_sfen` と `set_huffman_coded_pos` は呼び出し側から手数を受け取り、新しい履歴の起点を作る。
符号の構成と表現可能な局面の範囲は [ビット圧縮](compression.md) を参照する。
