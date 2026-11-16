# 決定記録

## D1: full-value strict変換は既存の保存用text変換から分離する
- 背景: 親design/architectureはBOM/NELを本文として保存し、置換/不正列/Unicode往復不一致を拒否するallocation不要のcount/emitを求める。既存text APIはBOM除去/NEL正規化を持つ
- 決定: StrictCodecのUTF8出力slice APIを新設し、callerが消去owner/予算を持つ。mixedは完全な値として最後のDBCS stateを拒否し、~~境界位置の冗長SO/SIは許可~~ → Sourceのmode別制御に従う（D3で訂正）、pair後半SO/SIはdataとする。純DBCSでは全pairをdataとして扱う
- 影響: 既存Codec/text public挙動は変更しない。native full-value admissionでありstream/chunk decoderの契約ではない。通常CargoへACS/Java/Nodeを入れない

## D2: SBCS dense表のFFFDを推測で分類しない
- 背景: 内部authorがdense SBCSにvalidity bitが無いことを確認し、genuine FFFDと未定義を表だけで同定できないと報告した。DBCSはMapping::getのOptionを保持できる
- 決定: rootが実ACS ConverterImplRemote CCSID37/273/290/1027の単byte256値とUFFFD encodeを2fresh JVMで観測した。全SBCSでFFFD出力0、UFFFD encodeは3Fで戻すとU001A。子verification/t1-sbcs-source.jsonへ合成数値だけ保存する。DBCSはNoneとSome(FFFD)を内部helperで区別する
- 影響: 追加の一次lookupを1回として記録する。未確認のdense表をFFFDという値だけで『無効』と一般化しない。root以外は原典/実機/Cargoを触らずinternal authorを進める


## D3: ACS実測で判明した有効scalarとmixed shiftを追加T6で訂正する
- 背景: rootが実ACS ConvTable930/939/1399/MixedMap/290/1027と内部SBCSクラスを直読した。930は1000930、939/1399は5123をSBCSとして使い、単独290/1027とは違う。単byte/Euro/shiftの合成入力を別々のJVMで2回ずつ測定した。既存UCM由来table/Codecの未知表現とSourceを同一と扱えない
- 破棄: ~~既存Codecの全公開挙動をそのまま正典として維持する~~、~~SO/SIはmodeに関わらず制御である~~を撤回する。ACSはSB modeではSOだけが制御、DB modeではSIだけが制御。SBのSIはliteral U000F、DBのSOはpair先頭data。既存Codecは両方を一律に捨て、Sourceの有効情報を失っていた
- 決定: T1新strictは直ちにSource mode規則を採る。次の独立T6で共有Codec ownerのmixed930/939 Euro E1↔U20AC、pure290/1027とmixedのSO/SI scalar mapping、mixed dispatchを訂正する。T2はT6完了も待つ。T1に後続修正を混ぜて単一taskの点検を曖昧にしない
- 例外: Sourceが複数の未定義byteをSUBへ潰すことも観測した。strictは未定義を拒否し、通常Codecの可視FFFDをSUBへ機械的に置換しない。Sourceが捨てた情報への例外であり、EuroやSIのgenuine scalarと混同しない。DBCS全表のACS一致をこのSBCS/shift観測から主張しない
- 影響: 子planned5からcoding中にT6を追加した事実を保持する。初期planned指標を書き換えず、coding完了時は実際の6件を記録する。旧数値契約の必要な箇所だけ原典事実で訂正し、旧根拠は取り消し線/参照で残す。原典/実機/secretを通常Cargoへ入れない。追加一次lookupはSBCS/shiftの同一論点として1、詳細のclass/実行回数はreceiptに残す


## D4: T1の通常/反証/Node無しと独立点検を確認してcommitする
- 結果: Linux/Windowsともebcdic4 test binariesで22 passed/failed0/ignored0、同じ4成果物のNode無し再実行22 passed。別構成/再実行を独立test件数へ加算しない。Linux fmt/clippy/workspace client型検査、Windows native MSVC clippy/test成功。receiptはverification/t1-linux.json/t1-windows.json
- 反証: BOM/NEL変化、endian、奇数UTF16、shift終端/誤ったSO dispatch、SBCS/DBCS best-fit、未定義pair置換、encode/decode部分書込み、suffix変更、count時heap allocationの13変異を各targeted testが実行失敗で検出。compile failureは加算せず、全mutation復元後にLinux一式を再実行した（t1-mutations.json）
- 点検: authorと別contextのT1 taskcheck R1はCHECK ok/FINDINGS0。Source観測はroot、内部reviewは原典照合を含まない。既存Codecの挙動変更はT6へ分離し、次は依存上T6を実施する
- 制限: 新strict純粋処理の合格。program/認証/実機/GUIの合格ではなく、T6のSource owner補正も未完了。child正式test/reviewとparent統合test/reviewはまだ別に必要
