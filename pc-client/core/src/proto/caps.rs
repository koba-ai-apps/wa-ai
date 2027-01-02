//! 能力の宣言（`caps` の言葉）から「何が出来るか」を出す（画面がボタンを出し分け・古いサーバーへ知らない命令を送らないため）。
//!
//! 条件はスマホの `Out.java`（canCli・canCliOpts・conv の送る行の関所）と同じ。**caps が来る前（空）は何も出来ない**（`ping` だけ）。
//! サーバーは知らない命令を `ng form` で断って**接続ごと切る**＝能力の無い命令は送らない事が大事。

use super::Caps;

impl Caps {
    /// 会話のパネル（sessions・watch・front）。
    pub fn can_conv(&self) -> bool {
        self.has("conv")
    }

    /// 許可の答えに、見ている問いの字の印 `m:<16桁>` を付けられる（サーバー・caps `permmark`・今の問いと違えばサーバーが答えない）。
    pub fn can_permmark(&self) -> bool {
        self.has("permmark")
    }

    /// 会話へ打てる（csay・csaid）。会話のパネルだけのサーバーは言わない。
    pub fn can_say(&self) -> bool {
        self.can_conv() && self.has("convsay")
    }

    /// 会話へファイルを付けられる（fput・fdat・fend・fsaved）。
    pub fn can_files(&self) -> bool {
        self.can_say() && self.has("files")
    }

    /// 返事のカードへ書ける（say）。
    pub fn can_reply(&self) -> bool {
        self.has("reply")
    }

    /// 選択肢を選べる（choose）。
    pub fn can_choose(&self) -> bool {
        self.has("choices")
    }

    /// 「/」の一覧を頼める（slash・サーバー）。打てるサーバーだけが言う。
    pub fn can_slash(&self) -> bool {
        self.can_say() && self.has("slash")
    }

    /// CLI の会話（Claude・Codex・Antigravity）にも「/」の一覧を返す（サーバー・caps `slash2`）。言わないサーバーは Claude のアプリの会話だけ。
    pub fn can_slash2(&self) -> bool {
        self.can_slash() && self.has("slash2")
    }

    /// Codex のアプリの会話（送れるカード）にも「/」の一覧を返す（サーバー・caps `slash3`）。Antigravity のアプリの会話には返さない。
    pub fn can_slash3(&self) -> bool {
        self.can_slash() && self.has("slash3")
    }

    /// 会話の「物の塊」（画像・成果物）を受け、中身を頼める（`sessions 11`・`oget`・サーバー・caps `objs`）。言わないサーバーには `sessions 10` まで。
    pub fn can_objs(&self) -> bool {
        self.can_cli_auth2() && self.has("objs")
    }

    /// SendUserFile の汎用ファイル（種類 `f`・`objfile 1`・caps `objfile`）を受け取れる。言わないサーバーへは `objfile 1` を送らない。
    pub fn can_objfile(&self) -> bool {
        self.can_objs() && self.has("objfile")
    }

    /// HTML・アーティファクトのプレビューの束（種類 `w`・`preview 1`・caps `preview`）を受け取れる。言わないサーバーへは `preview 1` を送らない。
    pub fn can_preview(&self) -> bool {
        self.can_objs() && self.has("preview")
    }

    /// 新しい Antigravity の会話の最初の文の頭に `/boost `・`/swarm ` を付けて始められる（サーバー・caps `agyboost`）。
    pub fn can_agy_boost(&self) -> bool {
        self.can_clinew2() && self.can_cli_agy() && self.has("agyboost")
    }

    /// 灰色の候補を送れる（hint）。
    pub fn can_hint(&self) -> bool {
        self.has("hint")
    }

    /// 直してほしい（fb）。
    pub fn can_fb(&self) -> bool {
        self.has("fb")
    }

    /// 監視専用の接続（notify）。
    pub fn can_notify(&self) -> bool {
        self.has("notify")
    }

    /// 使用量（usage・usage2）。
    pub fn can_usage(&self) -> bool {
        self.has("usage")
    }

    /// エージェントの窓口（anew・sessions 2）。
    pub fn can_agents(&self) -> bool {
        self.can_conv() && self.has("agents")
    }

    /// エージェントの並びを聞ける（agents）。読むだけのサーバー（agentsro）でも。
    pub fn can_scan_agents(&self) -> bool {
        self.can_conv() && (self.has("agents") || self.has("agentsro"))
    }

    /// CLI の会話（cli dirs・new・perm・stop・sessions 7）。
    pub fn can_cli(&self) -> bool {
        self.can_conv() && self.has("clilive") && self.has("convsay")
    }

    /// Antigravity CLI（gcli）も（sessions 8）。
    pub fn can_cli_agy(&self) -> bool {
        self.can_cli() && self.has("cliagy")
    }

    /// サーバーの表の種類の CLI の会話も出せる（`cliacp 1` を言った接続にだけ・`cli kinds` で名前と色が来る・caps `cliacp`）。
    /// 言わないサーバー（古いサーバー）へは `cliacp 1` を送らない（知らない命令で接続ごと切られる）。
    pub fn can_cli_acp(&self) -> bool {
        self.can_cli() && self.has("cliacp")
    }

    /// 種類ごとの「できる事の表」（`cap <種類> …`）が来る（`clicap 1` を言った接続にだけ・`cli kinds` の行の直後・caps `clicap`）。
    /// 言わないサーバー（古いサーバー）へは `clicap 1` を送らない（知らない命令で接続ごと切られる）。
    pub fn can_clicap(&self) -> bool {
        self.can_cli() && self.has("clicap")
    }

    /// 作業フォルダの選びで新しいフォルダを作れる（`cli mkdir`→`cli mkdird`・caps `climkdir`）。言わないサーバーへは送らない（知らない命令で接続ごと切られる）。
    pub fn can_cli_mkdir(&self) -> bool {
        self.can_cli() && self.has("climkdir")
    }

    /// ログインしていない CLI を知らせられる（sessions 9）。
    pub fn can_cli_auth(&self) -> bool {
        self.can_cli_agy() && self.has("cliauth")
    }

    /// ログイン切れの CLI も知らせられる（sessions 10）。
    pub fn can_cli_auth2(&self) -> bool {
        self.can_cli_auth() && self.has("cliauth2")
    }

    /// 新しい会話の選択肢の表を頼める（cli opts・サーバー）。
    pub fn can_cli_opts(&self) -> bool {
        self.can_cli() && self.has("cliopts")
    }

    /// モデル・強さ・権限を選んで始められる（cli new2・サーバー）。
    pub fn can_clinew2(&self) -> bool {
        self.can_cli() && self.has("clinew2")
    }

    /// 新しい会話の画面の「/」の一覧（`slash new:<種類> <印|-> <作業フォルダ|->`）と、最初の文の後ろの「添付: <道>」の行（サーバー・caps `clinew3`）。
    /// 言わないサーバーへは `slash new:` を送らない（形の外として接続ごと切られる）・新しい会話の画面に「/」と添付を出さない。
    pub fn can_clinew3(&self) -> bool {
        self.can_clinew2() && self.can_slash() && self.has("clinew3")
    }

    /// 右のサイドバーの行（ctx・todo・term）を頼める（サーバー・`side 1` を言った接続にだけ・見ている会話についてだけ来る）。
    pub fn can_side(&self) -> bool {
        self.can_conv() && self.has("side")
    }

    /// `ctx` の行を広い形（ウィンドウの確かさ・圧縮後の不明）で受けられる（サーバー・`side 2`・caps `ctxu`）。
    pub fn can_ctxu(&self) -> bool {
        self.can_side() && self.has("ctxu")
    }

    /// 1 本の接続で複数の会話を同時に追える（`watchset`・サーバー）。言わないサーバーは `watch` で 1 つだけ。
    pub fn can_mwatch(&self) -> bool {
        self.can_conv() && self.has("mwatch")
    }

    /// 会話ごとの素性（作業フォルダ・作った時刻・枝）を頼める（`smeta 1`→`sm`・caps `smeta`）。
    pub fn can_smeta(&self) -> bool {
        self.can_conv() && self.has("smeta")
    }

    /// 手で分けるプロジェクトを読み・動かせる（`proj 1`→`projs`・`pj`・`pjx`・`pa`・`proj <n> …`→`projd`・サーバー・caps `proj`）。
    /// 言わないサーバーへは送らない（知らない命令で接続ごと切られる）・その会話は「プロジェクトへ移動」を灰色にして未分類に出す。
    pub fn can_proj(&self) -> bool {
        self.can_conv() && self.has("proj")
    }

    /// プロジェクトを手で並べ替えられる（`proj <n> order <版> <id,…>`・サーバー・caps `projo`）。言わないサーバーへは送らない（知らない命令で接続ごと切られる）・「≡」を出さない。
    pub fn can_proj_order(&self) -> bool {
        self.can_proj() && self.has("projo")
    }

    /// ピン留めをサーバーが覚える（番号が `PROJ_PIN` の 1 つの群・`proj <n> pin|unpin <lid>`・サーバー・caps `projpin`）。言わないサーバーでは、今まで通りこの PC だけの覚え。
    pub fn can_proj_pin(&self) -> bool {
        self.can_proj() && self.has("projpin")
    }

    /// 会話の途中でモデル・エフォートを替えられる（`cmset2`・`cmt`・`cm`・`cmsaid`・サーバー・caps `model` と `cmany`）。言わないサーバーへは送らない。
    pub fn can_cm(&self) -> bool {
        self.can_conv() && self.has("model") && self.has("cmany")
    }

    /// 会話のアーカイブを読み・動かせる（`arch 1`→`archs`・`ar`・`arx`・`proj <n> arch|unarch|unarchp|delall …`→`projd`・サーバー・caps `arch`）。
    /// 言わないサーバーへは送らない（知らない命令で接続ごと切られる）・「アーカイブ」の項目を出さない。
    pub fn can_arch(&self) -> bool {
        self.can_conv() && self.has("arch")
    }

    /// 見ている会話の前の方を読める（`cmore`→`cbo`・`cme`・caps `cmore`）。言わないサーバーへは送らない（知らない命令で切られる）。
    pub fn can_more(&self) -> bool {
        self.can_conv() && self.has("cmore")
    }

    /// 入力欄の上に「候補」を出せる（`sugv`→`cli sug`・caps `sug`）。言わないサーバーへは `sugv` を送らない（知らない命令で切られる）。
    pub fn can_sug(&self) -> bool {
        self.can_conv() && self.has("sug")
    }

    /// 候補が出ない訳（`sugv 2`→`cli sgw`・caps `sugw`）を読める。`sug` と一緒に言うサーバーだけ（言わないサーバーへは `sugv 2` を送らない＝知らない値で切られる）。
    pub fn can_sug_why(&self) -> bool {
        self.can_sug() && self.has("sugw")
    }

    /// 会話を PC の画面のターミナルのウィンドウで続けられる（`topen`→`topened`・caps `topen`）。言わないサーバーへは送らない（知らない命令で切られる）。
    pub fn can_topen(&self) -> bool {
        self.can_conv() && self.has("topen")
    }

    /// CLI の会話（一覧の印 `o`・担当 `claude` のカード＝裏の会話）へも文を送れる（`csay`・訳は `csaid`・サーバー・caps `clisay`）。言わないサーバーは今まで通り閲覧のみ。
    pub fn can_cli_say(&self) -> bool {
        self.can_say() && self.has("clisay")
    }

    /// 印 `b` の CLI の会話でも 📎（ファイル）と「/」を出せる（サーバー・caps `clisay2`）。`clisay` を言うサーバーだけ。言わないサーバーは今まで通り（文だけ）。
    pub fn can_cli_say2(&self) -> bool {
        self.can_cli_say() && self.has("clisay2")
    }

    /// CLI の会話へ改行のある文も送れる（サーバー・caps `clisaynl`・サーバーが改行を空白につないで 1 行で打つ）。`clisay` を言うサーバーだけ。言わないサーバーは今まで通り改行を止める。
    pub fn can_cli_say_nl(&self) -> bool {
        self.can_cli_say() && self.has("clisaynl")
    }

    /// サーバーが改行を空白にせず貼り付けの中の改行のまま打つ（サーバー・caps `clisaynl2`）＝各行の頭の `/` `@` `!` `#` の止めは 1 行目だけでよい。
    /// `clisaynl` を言うサーバーだけ。`clisaynl` だけのサーバーは今まで通り全部の行を止める。
    pub fn can_cli_say_nl2(&self) -> bool {
        self.can_cli_say_nl() && self.has("clisaynl2")
    }

    /// 印 `b` の CLI の会話（裏の会話）も「止める」（`cli stop`・サーバーが attach で Esc を 1 回）で止められる（サーバー・caps `clistop`）。
    /// `clisay` を言うサーバーだけ。言わないサーバーは今まで通り印 `l` の会話だけ止める。
    pub fn can_cli_stop(&self) -> bool {
        self.can_cli_say() && self.has("clistop")
    }

    /// 考え中の CLI の会話（印 `l`）へも「後で送る」を預けずにすぐ送ってよい（サーバー・caps `cliq`）。サーバーが Codex は今の番へ差し込み（`csaid ok`）、
    /// Claude・Antigravity は番の終わりまで預かる（`csaid later`）＝PC 版を閉じても送られる。
    pub fn can_cli_queue(&self) -> bool {
        self.has("cliq")
    }

    /// サーバーが起こした裏の会話（印 `b`・`claude --bg`）が考え中でも送ってよい（サーバー・caps `cliqb`）。
    /// 送った文は Claude Code が預かって今の作業の区切りで読む（訳は `csaid later`）。`clisay` を言うサーバーだけ。
    pub fn can_cli_qb(&self) -> bool {
        self.can_cli_say() && self.has("cliqb")
    }

    /// 会話ごとのオンライン・オフライン（`pres` の行・サーバー・caps `presence`）を読める。会話のパネル（`conv`）が出る接続すべて。
    pub fn can_presence(&self) -> bool {
        self.can_conv() && self.has("presence")
    }

    /// 作業中に送った発言の印（`cbq` の行・サーバー・caps `cbq`）を読める。
    pub fn can_cbq(&self) -> bool {
        self.can_conv() && self.has("cbq")
    }

    /// 会話の呼び名（Wa-Ai の表示だけ）を付けられる（`alias`・`aliasd`・サーバー・caps `alias`）。
    pub fn can_alias(&self) -> bool {
        self.can_conv() && self.has("alias")
    }

    /// 裏の会話の「自動で再起動」を入れ切りできる（`keepalive`・`kad`・サーバー・caps `keepalive`）。裏の会話（印 b）を扱うサーバーだけ。
    pub fn can_keepalive(&self) -> bool {
        self.can_cli_say() && self.has("keepalive")
    }

    /// 会話の途中で権限（毎回聞く・自動・計画）を替えられる（`cmperm`・`cmp`・サーバー・caps `cmperm`）。モデル・エフォートの切り替え（`can_cm`）も言うサーバーだけ。
    pub fn can_cmperm(&self) -> bool {
        self.can_cm() && self.has("cmperm")
    }

    /// サーバーの預かり（caps `srvq`）: `srvq 1` を言えば、作業中の会話へ送った文をサーバーが預かり（`csaid queued`）、区切りで送る。
    /// 今の預かり（`q`・`qn`）が来て、`qdel`（取り消す）・`qnow`（今すぐ送信）・`qstop`（作業を止めて送信）を言える。言わないサーバーでは今まで通り PC 版が預かる。
    pub fn can_srvq(&self) -> bool {
        self.can_say() && self.has("srvq")
    }

    /// 預かりが「PC で画面（ダイアログ）が開いている」で止まっている時、サーバーに閉じてもらって送れる（`clidlg <会話> close`・サーバー・caps `clidlg`）。
    /// サーバーの預かり（`srvq`）を言うサーバーだけ。言わないサーバーは「閉じて送る」を出さない。
    pub fn can_clidlg(&self) -> bool {
        self.can_srvq() && self.has("clidlg")
    }

    /// 会話どうしの転送（`cfwd`→`cfwdd`・caps `xfwd`）。打てるサーバーだけが言う。言わないサーバーへは送らない（知らない命令で接続ごと切られる）。
    pub fn can_xfwd(&self) -> bool {
        self.can_say() && self.has("xfwd")
    }

    /// 一覧に出す CLI の会話の日数を接続ごとに選べる（`cliall <日数>`・サーバー・caps `cliallsel`）。言わないサーバーへ送ると接続ごと切られる。
    pub fn can_cli_all_sel(&self) -> bool {
        self.can_conv() && self.has("cliallsel")
    }

    /// PC の画面を映せる（`view`→`frame`・サーバー・caps `screen`＝撮り手がある時）。言わないサーバーへは送らない（知らない命令で接続ごと切られる）。
    pub fn can_screen(&self) -> bool {
        self.has("screen")
    }

    /// 画面が複数ある時に番号で選べる（`view` の範囲 `full:N`・画面の並びは `mons` の行・サーバー・caps `mons`）。
    pub fn can_mons(&self) -> bool {
        self.can_screen() && self.has("mons")
    }

    /// PC 版の画面共有の行（`pckeys 1`・画像の前の `parea`・操作の行・caps `pckeys`）。
    pub fn can_pckeys(&self) -> bool {
        self.can_screen() && self.has("pckeys")
    }

    /// PC 版へ動画（H.264）で映せる（`view … v|vk`→`vframe`・止まったら仕上げの 1 枚・caps `pcvideo`）。
    pub fn can_pcvideo(&self) -> bool {
        self.can_pckeys() && self.has("pcvideo")
    }

    /// 物理キーをスキャンコードのまま送れる（直接入力・`rawkeys 1`・`rkey`・`rheld`・caps `rawkeys`）。
    pub fn can_rawkeys(&self) -> bool {
        self.can_pckeys() && self.has("rawkeys")
    }

    /// PC のターミナルへ直に打てる（`tnew`・`tin`・`tsize`・`tclose`・サーバー・caps `term2`）。サーバーは、この端末の鍵が keys.json で
    /// `"admin": true`・鍵の通った TLS の接続・config の `"term": true` の時だけ言う（PC 版の鍵の admin は新しい版のサーバー付けられる）。
    pub fn can_term2(&self) -> bool {
        self.has("term2")
    }

    /// 会話の続きを、別のウィンドウでなくこの接続のターミナルで開ける（`tconv`・サーバー）。`term2` を言う接続だけが言う。
    pub fn can_tconv(&self) -> bool {
        self.can_term2() && self.has("tconv")
    }

    /// 言える一番高い `sessions` の段（0＝会話のパネルが無い）。段は上のほど多くの物を並べる（サーバーは段ごとに足す）。
    pub fn sessions_level(&self) -> u8 {
        if !self.can_conv() {
            return 0;
        }
        (1..=11u8).rev().find(|&n| self.can_sessions(n)).unwrap_or(1)
    }

    /// `sessions <段>` を言ってよいか（スマホの `Out.conv` の関所と同じ・0 はやめる＝いつも）。
    pub fn can_sessions(&self, level: u8) -> bool {
        match level {
            0 => true,
            1 => self.can_conv(),
            2 => self.can_agents(),
            3 => self.can_agents() && self.has("afiles"),
            4 => self.can_conv() && self.has("native"),
            5 => self.can_conv() && self.has("native") && self.has("nsay") && self.has("convsay"),
            6 => self.can_conv() && self.has("native") && self.has("nsay") && self.has("convsay") && self.has("cxnote"),
            7 => self.can_cli(),
            8 => self.can_cli_agy(),
            9 => self.can_cli_auth(),
            10 => self.can_cli_auth2(),
            11 => self.can_objs(),
            _ => false,
        }
    }

    /// この命令の行（印の前まで）を今のサーバーへ送ってよいか。**知らない命令は送らない**（`ping` だけいつも通す）。
    /// 画面のボタンの出し分けは上の `can_*` で・送る所の最後の関所はこれ（`Link::send_gated`）。
    pub fn allows(&self, line: &str) -> bool {
        let mut it = line.split(' ');
        let (cmd, a1) = (it.next().unwrap_or(""), it.next().unwrap_or(""));
        match cmd {
            "ping" => true,
            "notify" => self.can_notify(),
            "sessions" => a1.parse::<u8>().is_ok_and(|n| self.can_sessions(n)),
            "watch" | "front" => self.can_conv(),
            "topen" => self.can_topen() && line.split(' ').count() == 3,
            "watchset" => self.can_mwatch() && (1..=super::MWATCH_MAX).contains(&line.split(' ').skip(1).count()),
            "side" => self.can_side() && (matches!(a1, "0" | "1") || a1 == "2" && self.can_ctxu()),
            "smeta" => self.can_smeta() && a1 == "1",
            "proj" => (self.can_proj() && super::proj_line_ok(line) && (!super::is_order_line(line) || self.can_proj_order()) && (!super::is_pin_line(line) || self.can_proj_pin())) || (self.can_arch() && super::arch_line_ok(line)),
            "arch" => self.can_arch() && super::arch_line_ok(line),
            "projs" => self.can_proj() && line == super::CMD_PROJS_GET,
            "cmset2" => self.can_cm() && line.split(' ').count() == 4,
            // 宣言（`X 1|0`）と、会話への頼み（`alias <会話> <b64|->`・`keepalive <会話> on|off`）
            "alias" => self.can_alias() && (line.split(' ').count() == 3 || line.split(' ').count() == 2 && matches!(a1, "0" | "1")),
            "keepalive" => self.can_keepalive() && (line.split(' ').count() == 3 && matches!(line.split(' ').nth(2), Some("on" | "off")) || line.split(' ').count() == 2 && matches!(a1, "0" | "1")),
            "presence" => self.can_presence() && line.split(' ').count() == 2 && matches!(a1, "0" | "1"),
            "cbq" => self.can_cbq() && line.split(' ').count() == 2 && matches!(a1, "0" | "1"),
            "cmperm" => self.can_cmperm() && line.split(' ').count() == 3 && super::opt_perm_ok(line.split(' ').nth(2).unwrap_or("")),
            "sugv" => self.can_sug() && line.split(' ').count() == 2 && (matches!(a1, "0" | "1") || a1 == "2" && self.can_sug_why()),
            "cliacp" => self.can_cli_acp() && line == super::CMD_CLIACP,
            "clicap" => self.can_clicap() && line == super::CMD_CLICAP,
            "cmore" => self.can_more() && line.split(' ').count() == 5,
            "cliall" => self.can_cli_all_sel() && line.split(' ').count() == 2 && super::CLI_ALL_DAYS.iter().any(|d| d.to_string() == a1),
            "clisay" => self.can_cli_say() && line.split(' ').count() == 2 && matches!(a1, "0" | "1"),
            "csay" => self.can_say(),
            "cfwd" => self.can_xfwd() && line.split(' ').count() == 4,
            "srvq" => self.can_srvq() && line == super::CMD_SRVQ,
            "qdel" | "qnow" | "qgo" | "qstop" => self.can_srvq() && line.split(' ').count() == 2 && super::valid_srvq_id(a1),
            "clidlg" => self.can_clidlg() && (line == super::CMD_CLIDLG_ON || line.split(' ').count() == 3 && line.ends_with(" close") && super::valid_lid(a1)),
            "slash" if a1.starts_with("new:") => self.can_clinew3(),
            "slash" => self.can_slash(),
            "oget" => self.can_objs(),
            "objfile" => self.can_objfile() && line.split(' ').count() == 2 && matches!(a1, "0" | "1"),
            "preview" => self.can_preview() && line.split(' ').count() == 2 && matches!(a1, "0" | "1"),
            "say" => self.can_reply(),
            "choose" => self.can_choose(),
            "hint" => self.can_hint(),
            "fb" => self.can_fb(),
            "fput" | "fdat" | "fend" => self.can_files(),
            "agents" => self.can_scan_agents(),
            "anew" => self.can_agents(),
            "usage" | "usage2" => self.can_usage(),
            "view" => self.can_screen() && super::view::view_line_ok(line, self),
            "pckeys" => self.can_pckeys() && (line == "pckeys 0" || line == "pckeys 1"),
            "tap" | "up" | "mod" | "wheelf" | "hwheelf" | "pkey" | "text" | "paste" | "rawkeys" | "rkey" | "rheld" => super::pckeys::input_line_ok(line, self),
            "tnew" | "tin" | "tsize" | "tclose" => self.can_term2(),
            "tconv" => self.can_tconv() && line.split(' ').count() == 5,
            "cli" => match a1 {
                "dirs" | "new" | "perm" | "stop" => self.can_cli(),
                "opts" => self.can_cli_opts(),
                "new2" => self.can_clinew2(),
                "mkdir" => self.can_cli_mkdir() && line.split(' ').count() == 4,
                _ => false,
            },
            _ => false,
        }
    }
}
