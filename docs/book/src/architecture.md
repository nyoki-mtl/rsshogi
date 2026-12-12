# Rust の機能とクレート構成

`rsshogi` クレートは盤面、指し手、将棋のルール、各種データ形式を扱います。
`rsshogi-py` は PyO3 を使ってコアの機能を Python から使えるようにするバインディングです。

| ソース | 配布先 | 役割 |
|---|---|---|
| `crates/rsshogi/` | [crates.io](https://crates.io/crates/rsshogi) | Rust から直接使うコアライブラリ |
| `crates/rsshogi-py/` | [PyPI 標準版](https://pypi.org/project/rsshogi/) · [PyPI AVX2 版](https://pypi.org/project/rsshogi-avx2/) | Python の `rsshogi` パッケージ |

## コアクレートのモジュール階層

盤上の駒やマス、指し手を扱う基本型は `types` にあります。
`board` はこれらの型を用いて局面（`Position`）、局面履歴、利き、合法手の生成を扱います。
`mate` は盤面と利きの計算を使って 1 手詰めを探します。

棋譜の読み書きや学習データの入出力は `records`、定跡の検索や構築は `book` が担当します。
`labels` は指し手と Policy ラベルを変換します。
各モジュールに対応する機能は Cargo で選択できます。

## Cargo Feature フラグ一覧

デフォルトの機能指定は `default = []` です。
基本型、SFEN の読み書き、局面操作、合法手の生成、1 手詰め判定を利用できます。

| Feature | 有効になる機能 | 追加で有効になる feature または依存 |
|---|---|---|
| `hash-128` | Zobrist キーを 128 ビットにする。下位 64 ビットは 64 ビット構成と一致する | |
| `policy-labels` | Policy ラベル（2187 次元と 1496 次元）と指し手の変換 | |
| `position-serialization` | PackedSfen、HCP、PSV に用いる局面の符号化と復号 | |
| `svg` | `Position::to_svg` などによる盤面描画 | |
| `validation` | `Position::validate`、`validate_all`、`is_valid` による局面検証 | |
| `initial-positions` | `InitialPosition` による平手、駒落ち、空盤の初期配置 | |
| `book` | Native Book、DB2016、YBB、SBK の定跡処理 | `initial-positions`、`position-serialization`、`zstd` |
| `records` | 棋譜データモデル、KIF、KI2、CSA、JKF、学習バイナリの読み書き | `initial-positions`、`position-serialization`、`policy-labels`、`encoding_rs`、`serde`、`serde_json`、`ordered-float` |
| `python-data` | Python バインディングが使うデータ処理と描画、局面検証をまとめて有効化する | `book`、`records`、`position-serialization`、`svg`、`validation` |

## 探索エンジンで使う

探索エンジンは rsshogi の局面操作、合法性判定、手生成、反復判定を組み合わせます。
探索アルゴリズム、評価関数、置換表、持ち時間制御、定跡からの着手選択はエンジン側で実装します。

棋譜の再生で不成を含む合法手をすべて扱うなら `LegalAll` を使います。
探索用に一部の不成を省く場合は `Legal` を使います。
局面の適用と取り消しを探索で使う方法は [探索エンジンとの統合](internals/position/search-integration.md)を参照してください。

Rust の公開型と関数は [Rust API リファレンス](https://docs.rs/rsshogi)で確認できます。
データ構造やアルゴリズムは [内部設計とアルゴリズム](internals/index.md)で解説します。
