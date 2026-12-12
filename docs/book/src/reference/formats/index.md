# フォーマット仕様一覧

`rsshogi` が扱う形式は、対局の手順を記録する棋譜、局面から候補手を引く定跡、学習データの 3 つに分かれる。

## フォーマット変換ハブ

| やりたいこと | 変換に使う型と API |
| :--- | :--- |
| KIF、KI2、CSA、JKF で棋譜を交換する | 入力を [`Record`](../records.md) に読み、出力先の形式で書き出す。 |
| 外部定跡を Native Book に変換する | DB2016、YBB、SBK の各 reader から [`write_native_book`](book-architecture.md#外部形式からの変換) を呼ぶ。 |
| 外部定跡を編集して保存する | Rust の [`BookDatabase` または `BookDatabasePatch`](book-architecture.md) を使う。 |
| 局面から HCP、HCPE、PackedSfen、PSV を作る | Python の [`Board`](../../python/board.md) を使う。Rust の API は [学習用バイナリ仕様](training-binaries.md) を参照。 |
| 評価値付き手順や自己対局の探索統計を保存する | `Record` から [PACK](training-binaries.md#4-pack-フォーマット仕様) や [SBINPACK](../sbinpack.md) を生成できる。[SAZPACK](../sazpack.md) には専用の対局データ型を使う。 |

## 1. 棋譜フォーマット（KIF / KI2 / CSA / JKF）

1 局の指し手、消費時間、コメント、対局者情報などを記録するテキストフォーマット群である。
`Record` を経由して変換できるが、保持できる情報は形式によって異なる。
例えば CSA は本手順だけを書き出し、KI2 への出力では消費時間が省かれる。
出力先で表現できない終局理由や勝者の組み合わせは、書き出しエラーになる場合がある。

| 項目 | [KIF](kif.md) | [KI2](ki2.md) | [CSA](csa.md) | [JKF](jkf.md) |
| :--- | :--- | :--- | :--- | :--- |
| 主な用途 | 将棋ソフト間の標準交換、観戦記 | 新聞や書籍に近い人間向け表記 | コンピュータ将棋対局、通信プロトコル | Web アプリケーション、プログラム処理 |
| 文字コード | UTF-8 / Shift_JIS | UTF-8 / Shift_JIS | UTF-8 / Shift_JIS | UTF-8（JSON 標準） |
| 指し手表記 | `７六歩(77)`（手数と移動元座標あり） | `▲７六歩`（相対動作表記で移動元省略） | `+7776FU`（移動元、移動先、成後の駒種） | 構造化 JSON オブジェクト |
| 分岐手順（変化） | ○（`変化：N手`） | ○（`変化：N手`） | ✕（仕様上非対応） | ○（`"forks"` 配列） |
| 消費時間の精度 | 秒単位（`MM:SS` / `HH:MM:SS`） | ✕（記録なし） | 秒 / ミリ秒単位（`T12` / V3.0 は `T6.123`） | 秒単位（`time.now` / `time.total`） |
| 指し手コメント | ○（`*コメント`） | ○（`*コメント`） | ○（`'*コメント`） | ○（`"comments"` 配列） |
| 終局表記と要約行がない場合 | `main_terminal = None`（`Invalid`） | `SpecialMove::Interrupt`（`Paused`） | `main_terminal = None`（`Invalid`） | `main_terminal = None`（`Invalid`） |

### 棋譜変換の実装例

#### Python

```python
from rsshogi.record import Record

# KIF 文字列をパースして他フォーマットへ変換する
record = Record.from_kif_str(kif_text)
csa_text = record.to_csa()
ki2_text = record.to_ki2()
jkf_text = record.to_jkf()

# Shift_JIS（cp932）で KIF ファイルに書き出す
record.write_kif("game_sjis.kif", encoding="cp932")
```

#### Rust

Rust では `rsshogi` クレートの `records` feature を有効にすることで、各フォーマットの関数を利用できる。
KI2 のパースおよびエクスポート関数は独立した `ki2` サブモジュールではなく、`rsshogi::records::formats::kif` モジュール内で定義され、`rsshogi::records::formats::*` および `rsshogi::records::*` に再エクスポートされている。

```rust
use rsshogi::records::formats::{
    csa::{export_csa, parse_csa_str},
    jkf::{export_jkf, parse_jkf_str},
    kif::{export_ki2, export_kif, parse_ki2_str, parse_kif_str},
};

let record = parse_kif_str(kif_text)?;
let csa_text = export_csa(&record)?;
let ki2_text = export_ki2(&record)?;
let jkf_text = export_jkf(&record)?;
```

## 2. 定跡フォーマット（Native Book / YaneuraOu / SBK）

局面から候補手、評価値、探索深さ、採択回数（重み）へのマッピングを保持するフォーマット群である。
`rsshogi` のアーキテクチャと変換規則の詳細は [定跡アーキテクチャ](book-architecture.md) を参照。

| 項目 | [Native Book v4](book.md) | [YaneuraOu DB2016](yaneuraou.md) | [YaneuraOu YBB](yaneuraou.md) | [ShogiHome SBK](sbk.md) |
| :--- | :--- | :--- | :--- | :--- |
| 形式 | 不変本体 + 追記ログ（`.book`） | テキスト（`.db`） | 固定長バイナリ（`.ybb`） | Protobuf バイナリ（`.sbk`） |
| 局面キー | 32B 正規形 `PackedSfen`（手数なし） | 正規化 SFEN 文字列 | 32 バイトの `PackedSfen` と手数（設定で省略可） | SFEN + `PackedSfen` 索引 + `state_id` |
| 保持フィールド | 指し手、未評価/cp/詰み/bound、任意 depth、depth_kind、表示順、コメント、title/description | `mv`, `ponder`, `score` (`Option<i32>`), `depth` (`Option<u32>`), `count` (`Option<u64>`), `comment` | `mv`, `eval` (`i16`), `depth` (`Option<u16>`), `ply` (`u16`) | `mv`, `evaluation` (`Option<i32>`), `weight` (`Option<i32>`), `next_state_id`, `evals`, `comment` |
| 読み込み方式 | RAM のブロック索引 + 独立圧縮ブロックの部分読込 + 差分索引 | ストリーミング走査または二分探索 | メモリ保持またはファイル参照。検索は `PackedSfen` 二分探索、全件走査はバッファ付き逐次読込 | `PackedSfen` 二分探索 + オンデマンド Protobuf 復号 |
| 書き出し対応 | ○（`NativeBookEditor` / `NativeBookBuilder`） | ○（`YaneuraOuDb2016Writer` / `BookDatabase::write_yaneuraou_db2016`） | ○（`YbbWriter` / `BookDatabase::write_ybb`） | ○（`BookDatabase::write_sbk`） |
| Python 対応 | `NativeBook`, `NativeBookEditor`, `NativeBookBuilder` | `YaneuraOuBook`（読み取り専用） | ✕（Rust のみ） | `SbkBook`（読み取り専用） |

YBB は `YbbBook` で読み込み、`YbbEntry` を走査できる。
`YbbBook::write_native_book(path, &options)` で Native Book へ直接変換できる。
変換設定と欠落フィールドの扱いは [外部形式からの変換](book-architecture.md#外部形式からの変換) を参照。
`BookDatabase` への取り込みは、呼び出し側で局面と候補手を変換する。

## 3. 学習および圧縮バイナリフォーマット

ニューラルネットワークの学習データ生成、大規模棋譜の高速ストリーム処理、および MCTS 自己対局ログの保存に特化したバイナリフォーマット群である。

| フォーマット | 1 要素のサイズ | 主な用途 | 詳細ページ |
| :--- | :--- | :--- | :--- |
| `HuffmanCodedPos` (HCP) | 32 バイト固定 | Apery / cshogi 互換のハフマン符号化局面 | [学習用バイナリ仕様](training-binaries.md) |
| `HuffmanCodedPosAndEval` (HCPE) | 38 バイト固定 | HCP + 評価値 + 最善手 (`AperyMove`) + 勝敗結果 | [学習用バイナリ仕様](training-binaries.md) |
| `PackedSfen` | 32 バイト固定 | YaneuraOu 互換のビットパック局面 | [学習用バイナリ仕様](training-binaries.md) |
| `PackedSfenValue` (PSV) | 40 バイト固定 | 局面と評価値、指し手、手数、勝敗を保存。Python API の勝敗コードは詳細ページを参照 | [学習用バイナリ仕様](training-binaries.md#3-packedsfen-32b-と-packedsfenvalue-40b) |
| `PACK` | 可変長（対局単位） | 開始局面、本手順（`AperyMove`）、評価値、終局結果を保存 | [学習用バイナリ仕様](training-binaries.md#4-pack-フォーマット仕様) |
| `SBINPACK` (`SBN2`) | 可変長（チャンク / チェーン） | 合法手インデックスと評価値差分による高圧縮棋譜ストリーム | [sbinpack フォーマット仕様](../sbinpack.md) |
| `SAZPACK` (`SAZ2` v4) | 可変長（チャンク） | AlphaZero 型 MCTS 自己対局のゲーム統計と疎な方策分布の保存 | [sazpack フォーマット仕様](../sazpack.md) |

## 関連項目

- [Record と棋譜データモデル](../records.md)
- [定跡アーキテクチャ](book-architecture.md)
- [局面圧縮の仕組み（HCP / PackedSfen）](../../internals/serialization/compression.md)
