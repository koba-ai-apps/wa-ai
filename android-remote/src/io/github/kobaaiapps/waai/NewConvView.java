package io.github.kobaaiapps.waai;

import io.github.kobaaiapps.waai.core.Msg;
import android.content.Context;
import android.content.SharedPreferences;
import android.graphics.Typeface;
import android.text.Editable;
import android.text.TextUtils;
import android.text.TextWatcher;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.widget.EditText;
import android.widget.HorizontalScrollView;
import android.widget.LinearLayout;
import android.widget.TextView;

import java.util.ArrayList;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;

import io.github.kobaaiapps.waai.core.Conv;
import io.github.kobaaiapps.waai.core.Proj;
import io.github.kobaaiapps.waai.core.SkinTable;

/**
 * 「新しい会話」の 1 枚画面（AI・★お気に入り/最近/検索付きフォルダ・モデル・エフォート・権限・プリセット・スキン）。
 * 最初の文と音声入力と「始める」ボタンは画面下部の共通入力欄（cvInput）をそのまま使う。
 */
final class NewConvView {

    interface Host {
        String pcName();
        Map<String, Boolean> agents();
        Set<String> noLogin();
        Set<String> expired();
        Conv.Dirs cliDirs();
        boolean cliOptsOk();
        Conv.CliOpts cliOpts(String kind);
        String kind();
        String dir();
        String dirQuery();
        String model();
        String effort();
        String perm();
        SkinTable.Roles roles();
        int skinId();
        boolean waiting();
        void onPickKind(String kind);
        void onPickDir(String dir);
        void onDirQueryChanged(String q);
        void onPickModel(String model);
        void onPickEffort(String effort);
        void onPickPerm(String perm);
        /** サーバーが Antigravity のオーケストラ（/boost・/swarm）を受ける（caps に agyboost）。 */
        boolean orchOk();
        /** 今選んでいるオーケストラ（null＝なし・boost・swarm）。 */
        String orch();
        void onPickOrch(String orch);
        void onApplyPreset(NewConvLogic.Preset preset);
        void onNote(String msg);
        void onRedraw();
        /** サーバーが新しいフォルダを作れる。 */
        boolean mkdirOk();
        /** 新しいフォルダを PC に作る頼みを送る（parent null＝ホーム）。送れたか。答えは onMkdird で来る。 */
        boolean onMkdir(String parent, String name);
    }

    private final Context ctx;
    private final SharedPreferences prefs;
    private final Host host;
    private final Typeface font;
    private final Typeface boldFont;
    private final float density;

    private LinearLayout root;
    private LinearLayout dirListBox;
    private EditText searchField;
    private boolean settingSearchText;
    private String lastStructSig;
    private String lastDirSig;

    NewConvView(Context ctx, SharedPreferences prefs, Host host, Typeface font, Typeface boldFont) {
        this.ctx = ctx;
        this.prefs = prefs;
        this.host = host;
        this.font = font;
        this.boldFont = boldFont != null ? boldFont : Typeface.DEFAULT_BOLD;
        this.density = ctx.getResources().getDisplayMetrics().density;
    }

    private int dp(int v) {
        return Math.round(v * density);
    }

    View root() {
        if (root == null) {
            root = new LinearLayout(ctx);
            root.setOrientation(LinearLayout.VERTICAL);
        }
        return root;
    }

    void reset() {
        lastStructSig = null;
        lastDirSig = null;
    }

    void render() {
        root();
        trySelectMade();
        NewConvSkin sk = NewConvSkin.of(host.skinId(), host.roles());
        String kind = host.kind();
        boolean live = Conv.isLive(kind);
        boolean optsOk = live && host.cliOptsOk();
        Conv.CliOpts opts = optsOk ? host.cliOpts(kind) : null;

        String structSig = buildStructSig(sk, kind, live, optsOk, opts);
        if (!structSig.equals(lastStructSig)) {
            lastStructSig = structSig;
            lastDirSig = null;
            rebuildAll(sk, kind, live, optsOk, opts);
        } else if (live) {
            refreshDirs(sk);
        }
    }

    private String buildStructSig(NewConvSkin sk, String kind, boolean live, boolean optsOk, Conv.CliOpts opts) {
        StringBuilder sb = new StringBuilder();
        sb.append(sk.id).append('|').append(sk.dark).append('|')
                .append(host.pcName()).append('|')
                .append(kind).append('|')
                .append(optsOk).append('|')
                .append(host.model()).append('|')
                .append(host.effort()).append('|')
                .append(host.perm()).append('|')
                .append(NewConvLogic.orchKind(kind) && host.orchOk()).append(NewConvLogic.orchWords(kind)).append(host.orch()).append('|')   // 表の orch が後から来ても作り直す
                .append(prefs.getString(NewConvLogic.PREF_PRESETS, "")).append('|')
                .append(saving).append(delArmedId).append('|')   // 名前の欄・削除の 1 回目
                .append(host.mkdirOk()).append(mkOpen).append(mkWaiting).append(mkHome)   // 新しいフォルダの欄
                .append(mkOpen ? host.dir() + "|" + selectedDirLabel() : "").append('|');
        for (Map.Entry<String, Boolean> e : host.agents().entrySet()) {
            sb.append(e.getKey()).append('=').append(e.getValue()).append(',');
        }
        sb.append('|').append(host.noLogin().size()).append(',').append(host.expired().size());
        if (opts != null) {
            sb.append('|').append(opts.defModel).append(':');
            for (Conv.OptModel m : opts.models) {
                sb.append(m.id).append('(').append(m.efforts.size()).append(')');
            }
            sb.append(':').append(TextUtils.join(",", opts.perms));
        }
        return sb.toString();
    }

    private void rebuildAll(final NewConvSkin sk, final String kind, boolean live, boolean optsOk, Conv.CliOpts opts) {
        root.removeAllViews();
        dirListBox = null;

        // 1. ヘッダー帯はに外した: 「新しい会話（設定）」「PC: 名前」は頭の題と PC のタブに同じ物がある（重複）・見た目は ⚙「画面」のスキン

        // 2. プリセット段
        addPresetsSection(sk, kind);

        // 3. AI 段
        addAiSection(sk, kind);

        // 4. フォルダ段（検索＋★お気に入り＋最近順）
        if (live) {
            addFolderSection(sk);
        } else {
            TextView info = label(
                    Msg.t("ncv.first", "ai", Conv.agentName(kind)),
                    14, sk.muted, false);
            info.setPadding(dp(4), dp(6), dp(4), dp(6));
            root.addView(info);
        }

        // 5. モデル・エフォート・権限段（新しい版のサーバーのみ）
        if (optsOk) {
            addOptsSection(sk, opts);
        }

        // 6. オーケストラ（Antigravity だけ・サーバーが agyboost を言う時だけ）
        if (live && NewConvLogic.orchKind(kind) && host.orchOk()) {
            addOrchSection(sk, kind);
        }
    }

    /** オーケストラ「なし／Boost／Swarm（枠を多く使う）」。選ぶと最初の文の頭に /boost か /swarm が付く（送る時に付ける・欄の字は変えない）。 */
    private void addOrchSection(NewConvSkin sk, String kind) {
        LinearLayout box = cardBox(sk);
        box.addView(label(Msg.t("ns.orchestra"), 14, sk.muted, true));
        List<View> btns = new ArrayList<>();
        for (final String o : NewConvLogic.orchOptions(kind)) {   // 語はサーバーの表の orch（無ければ boost・swarm）
            boolean on = eqStr(o, NewConvLogic.orchNorm(host.orch(), kind));
            TextView b = chip(sk, NewConvLogic.orchLabel(o), on, 14);
            b.setOnClickListener(new View.OnClickListener() {
                public void onClick(View v) {
                    host.onPickOrch(o);
                }
            });
            btns.add(b);
        }
        addWrapped(box, btns, dp(6));
        StringBuilder heads = new StringBuilder();
        for (String w : NewConvLogic.orchWords(kind)) heads.append(heads.length() == 0 ? "" : Msg.t("ncv.or")).append(Msg.t("ncv.cmd", "w", w));
        TextView note = label(Msg.t("ncv.orch_note", "heads", heads.toString()), 12, sk.faint, false);
        note.setPadding(0, dp(6), 0, 0);
        box.addView(note);
        addSection(box);
    }

    private void addPresetsSection(final NewConvSkin sk, final String kind) {
        LinearLayout box = cardBox(sk);
        ShortRow head = new ShortRow(ctx);   // 狭い・字が大きい時は右のボタンを短く（見出しが 1 字ずつ折り返さない）
        head.setGravity(Gravity.CENTER_VERTICAL);
        TextView title = label(Msg.t("ns.presets"), 14, sk.muted, true);
        title.setSingleLine(true);
        title.setEllipsize(android.text.TextUtils.TruncateAt.END);
        head.addView(title, new LinearLayout.LayoutParams(0, -2, 1));
        TextView saveBtn = chip(sk, Msg.t("ncv.save_now"), saving, 13);
        saveBtn.setSingleLine(true);
        saveBtn.setContentDescription(Msg.t("ncv.save_now"));
        head.choices(saveBtn, Msg.t("ncv.save_now"), Msg.t("ncv.save_short"), "＋");
        saveBtn.setOnClickListener(new View.OnClickListener() {
            public void onClick(View v) {
                startSavePreset();
            }
        });
        head.addView(saveBtn);
        box.addView(head);
        if (saving) addSaveRow(sk, box);   // 名前の欄はカードの中（OS の確認画面を使わない）

        final List<NewConvLogic.Preset> list = loadPresets();
        if (list.isEmpty()) {
            TextView empty = label(Msg.t("ncv.preset_empty"), 13, sk.faint, false);
            empty.setPadding(0, dp(4), 0, 0);
            box.addView(empty);
        } else {
            HorizontalScrollView hs = new HorizontalScrollView(ctx);
            hs.setHorizontalScrollBarEnabled(false);
            LinearLayout row = hRow();
            for (final NewConvLogic.Preset pr : list) {
                boolean active = pr.kind.equals(kind)
                        && (pr.dir.isEmpty() || pr.dir.equals(host.dir()))
                        && eqStr(pr.model, host.model())
                        && eqStr(pr.effort, host.effort())
                        && pr.perm.equals(host.perm());
                // 削除は 2 回押し（長押しで「もう一度押すと削除」に変わる・0.4 秒未満は無視・3 秒で戻る）
                final boolean armed = pr.id.equals(delArmedId);
                TextView c = chip(sk, armed ? Msg.t("ncv.preset_armed", "name", pr.name, "del", io.github.kobaaiapps.waai.core.Words.DELETE_ARMED()) : pr.name, active || armed, 13);
                if (armed) c.setTextColor(sk.accentText);
                c.setContentDescription(Msg.t(armed ? "ncv.preset_del_desc" : "ncv.preset_desc", "name", pr.name));
                c.setOnClickListener(new View.OnClickListener() {
                    public void onClick(View v) {
                        if (!pr.id.equals(delArmedId)) {
                            host.onApplyPreset(pr);
                            return;
                        }
                        int a = io.github.kobaaiapps.waai.core.CliKeep.arm(delArmedAt, android.os.SystemClock.uptimeMillis());
                        if (a == 2) deletePreset(pr);
                        else if (a == 0) disarmDelete();   // 3 秒過ぎ（戻す予約より先に押した）＝元に戻す
                    }
                });
                c.setOnLongClickListener(new View.OnLongClickListener() {
                    public boolean onLongClick(View v) {
                        armDelete(pr);
                        return true;
                    }
                });
                LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(-2, -2);
                lp.rightMargin = dp(6);
                row.addView(c, lp);
            }
            hs.addView(row);
            LinearLayout.LayoutParams hl = new LinearLayout.LayoutParams(-1, -2);
            hl.topMargin = dp(6);
            box.addView(hs, hl);
        }
        addSection(box);
    }

    private void addAiSection(NewConvSkin sk, final String curKind) {
        LinearLayout box = cardBox(sk);
        box.addView(label("AI", 14, sk.muted, true));
        List<View> btns = new ArrayList<>();
        Set<String> noLogin = host.noLogin();
        Set<String> expired = host.expired();
        for (Map.Entry<String, Boolean> e : host.agents().entrySet()) {
            if (e.getValue() == null || !e.getValue() || !Conv.isLive(e.getKey())) continue;   // 新しい会話は CLI の会話だけ
            final String k = e.getKey();
            final boolean grey = noLogin.contains(k);
            final boolean exp = !grey && expired.contains(k);
            final String name = Conv.agentName(k);
            String txt = exp ? Msg.t("ncv.expired", "name", name) : name;
            boolean on = k.equals(curKind);
            TextView b = chip(sk, txt, on, 14);
            if (grey) b.setAlpha(0.4f);
            else if (exp) b.setAlpha(0.68f);
            if (grey) {
                b.setOnClickListener(new View.OnClickListener() {
                    public void onClick(View v) {
                        host.onNote(Conv.loginTapNote(k));
                    }
                });
                b.setOnLongClickListener(new View.OnLongClickListener() {
                    public boolean onLongClick(View v) {
                        host.onPickKind(k);
                        return true;
                    }
                });
            } else {
                b.setOnClickListener(new View.OnClickListener() {
                    public void onClick(View v) {
                        if (exp) host.onNote(Conv.expiredTapNote(k));
                        host.onPickKind(k);
                    }
                });
            }
            btns.add(b);
        }
        addWrapped(box, btns, dp(6));
        addSection(box);
    }

    private void addFolderSection(final NewConvSkin sk) {
        LinearLayout box = cardBox(sk);
        LinearLayout head = hRow();
        head.setGravity(Gravity.CENTER_VERTICAL);
        head.addView(label(Msg.t("ns.folder"), 14, sk.muted, true), new LinearLayout.LayoutParams(0, -2, 1));
        if (host.mkdirOk()) {   // サーバーが climkdir を言う時だけ
            TextView mkBtn = chip(sk, Msg.t("ns.plus_folder"), mkOpen, 13);
            mkBtn.setOnClickListener(new View.OnClickListener() {
                public void onClick(View v) {
                    startMkdir();
                }
            });
            head.addView(mkBtn);
        }
        box.addView(head);
        if (mkOpen && host.mkdirOk()) addMkdirRow(sk, box);

        if (searchField == null) {
            searchField = new EditText(ctx);
            searchField.setSingleLine(true);
            searchField.setHint(Msg.t("ns.folder_search"));
            if (font != null) searchField.setTypeface(font);
            searchField.setTextSize(TypedValue.COMPLEX_UNIT_SP, 15);
            searchField.setPadding(dp(10), dp(8), dp(10), dp(8));
            searchField.setMinimumHeight(dp(44));
            searchField.addTextChangedListener(new TextWatcher() {
                public void beforeTextChanged(CharSequence s, int start, int count, int after) {}
                public void onTextChanged(CharSequence s, int start, int before, int count) {}
                public void afterTextChanged(Editable s) {
                    if (settingSearchText) return;
                    host.onDirQueryChanged(s.toString());
                }
            });
        } else if (searchField.getParent() instanceof ViewGroup) {
            ((ViewGroup) searchField.getParent()).removeView(searchField);
        }
        searchField.setTextColor(sk.fg);
        searchField.setHintTextColor(sk.faint);
        searchField.setBackground(sk.sunkenDrawable(density));
        String wantQ = host.dirQuery();
        if (!wantQ.equals(searchField.getText().toString())) {
            settingSearchText = true;
            searchField.setText(wantQ);
            searchField.setSelection(wantQ.length());
            settingSearchText = false;
        }
        LinearLayout.LayoutParams sl = new LinearLayout.LayoutParams(-1, -2);
        sl.topMargin = dp(6);
        box.addView(searchField, sl);

        dirListBox = new LinearLayout(ctx);
        dirListBox.setOrientation(LinearLayout.VERTICAL);
        LinearLayout.LayoutParams dl = new LinearLayout.LayoutParams(-1, -2);
        dl.topMargin = dp(6);
        box.addView(dirListBox, dl);
        addSection(box);
        refreshDirs(sk);
    }

    private void refreshDirs(final NewConvSkin sk) {
        if (dirListBox == null) return;
        Conv.Dirs d = host.cliDirs();
        String favRaw = prefs.getString(NewConvLogic.PREF_FAV_DIRS, "");
        String recRaw = prefs.getString(NewConvLogic.PREF_RECENT_DIRS, "");
        StringBuilder sig = new StringBuilder()
                .append(sk.id).append('|').append(sk.dark).append('|')
                .append(host.dir()).append('|').append(host.dirQuery()).append('|')
                .append(favRaw).append('|').append(recRaw).append('|');
        if (d != null) {
            for (String[] x : d.dirs) sig.append(x[1]).append(',');
        }
        if (sig.toString().equals(lastDirSig)) return;
        lastDirSig = sig.toString();

        dirListBox.removeAllViews();
        if (d == null || d.dirs.isEmpty()) {
            dirListBox.addView(label(Msg.t("ncv.no_dirs"), 14, sk.faint, false));
            return;
        }
        Set<String> favs = new LinkedHashSet<>(NewConvLogic.decodeStrList(favRaw));
        List<String> recent = NewConvLogic.decodeStrList(recRaw);
        List<NewConvLogic.DirEntry> entries = NewConvLogic.filterAndSortDirs(d.dirs, favs, recent, host.dirQuery());
        if (entries.isEmpty()) {
            dirListBox.addView(label(Msg.t("ns.folder_none"), 14, sk.faint, false));
            return;
        }
        for (final NewConvLogic.DirEntry en : entries) {
            final boolean on = en.path.equals(host.dir());
            LinearLayout row = hRow();
            row.setGravity(Gravity.CENTER_VERTICAL);
            row.setPadding(dp(8), dp(6), dp(8), dp(6));
            row.setMinimumHeight(dp(48));
            row.setBackground(sk.chipDrawable(density, on));

            TextView star = label(en.favorite ? "★" : "☆", 18, en.favorite ? sk.accentText : sk.faint, true);
            star.setGravity(Gravity.CENTER);
            star.setMinimumWidth(dp(40));
            star.setMinimumHeight(dp(40));
            star.setContentDescription(Msg.t(en.favorite ? "ncv.fav_off" : "ncv.fav_on"));
            star.setOnClickListener(new View.OnClickListener() {
                public void onClick(View v) {
                    toggleFavoriteDir(en.path);
                    refreshDirs(sk);
                }
            });
            row.addView(star);

            LinearLayout texts = new LinearLayout(ctx);
            texts.setOrientation(LinearLayout.VERTICAL);
            TextView title = label((on ? "● " : "") + en.label, 15, sk.fg, true);
            title.setMaxLines(1);
            title.setEllipsize(TextUtils.TruncateAt.END);
            texts.addView(title);
            TextView sub = label(en.path, 12, sk.muted, false);
            sub.setMaxLines(1);
            sub.setEllipsize(TextUtils.TruncateAt.START);
            texts.addView(sub);
            row.addView(texts, new LinearLayout.LayoutParams(0, -2, 1));

            row.setOnClickListener(new View.OnClickListener() {
                public void onClick(View v) {
                    host.onPickDir(en.path);
                }
            });

            LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(-1, -2);
            lp.topMargin = dp(5);
            dirListBox.addView(row, lp);
        }
    }

    private void addOptsSection(NewConvSkin sk, Conv.CliOpts opts) {
        LinearLayout box = cardBox(sk);
        if (opts == null || opts.models.isEmpty()) {
            box.addView(label(Msg.t("ncv.models_wait"), 14, sk.muted, false));
            addSection(box);
            return;
        }
        // モデル（「既定」を先頭に）
        box.addView(label(Msg.t("side.model"), 14, sk.muted, true));
        List<View> mBtns = new ArrayList<>();
        TextView defM = chip(sk, Msg.t("ns.default"), host.model() == null, 14);
        defM.setOnClickListener(new View.OnClickListener() {
            public void onClick(View v) {
                host.onPickModel(null);
            }
        });
        mBtns.add(defM);
        for (final Conv.OptModel m : opts.models) {
            boolean on = m.id.equals(host.model());
            TextView b = chip(sk, m.name, on, 14);
            b.setOnClickListener(new View.OnClickListener() {
                public void onClick(View v) {
                    host.onPickModel(m.id);
                }
            });
            mBtns.add(b);
        }
        addWrapped(box, mBtns, dp(6));

        // エフォート（選んだモデルの段がある時だけ・先頭に「既定」）
        List<String> efforts = opts.effortsFor(host.model());
        if (!efforts.isEmpty()) {
            TextView eh = label(Msg.t("terms.effort"), 14, sk.muted, true);
            eh.setPadding(0, dp(10), 0, 0);
            box.addView(eh);
            List<View> eBtns = new ArrayList<>();
            TextView defE = chip(sk, Msg.t("ns.default"), host.effort() == null, 14);
            defE.setOnClickListener(new View.OnClickListener() {
                public void onClick(View v) {
                    host.onPickEffort(null);
                }
            });
            eBtns.add(defE);
            for (final String ef : efforts) {
                boolean on = ef.equals(host.effort());
                TextView b = chip(sk, io.github.kobaaiapps.waai.core.Words.effort(ef), on, 14);   // low → 低（共通の言葉の表）
                b.setOnClickListener(new View.OnClickListener() {
                    public void onClick(View v) {
                        host.onPickEffort(ef);
                    }
                });
                eBtns.add(b);
            }
            addWrapped(box, eBtns, dp(6));
        }

        // 権限（サーバーの表にある型だけ・毎回聞く・自動〈表に auto が来た AI だけ〉・計画だけ）
        TextView ph = label(Msg.t("ns.permission"), 14, sk.muted, true);
        ph.setPadding(0, dp(10), 0, 0);
        box.addView(ph);
        List<View> pBtns = new ArrayList<>();
        for (final String pm : NewConvLogic.allowedPerms(opts)) {
            boolean on = pm.equals(host.perm());
            TextView b = chip(sk, NewConvLogic.permLabel(pm), on, 14);
            b.setOnClickListener(new View.OnClickListener() {
                public void onClick(View v) {
                    host.onPickPerm(pm);
                }
            });
            pBtns.add(b);
        }
        addWrapped(box, pBtns, dp(6));
        String noAuto = NewConvLogic.noAutoNote(opts);   // 自動の無い AI は、選びの下に「この AI には自動がありません」
        if (noAuto != null) {
            TextView na = label(noAuto, 12, sk.faint, false);
            na.setPadding(0, dp(6), 0, 0);
            box.addView(na);
        }
        // 「自動」を選んだ時の一言（AI ごとに事実どおり）・型ごとの説明はサーバーの表（pd_*_t）が先
        String autoNote = NewConvLogic.permNote(host.perm(), host.kind());
        if (autoNote != null) {
            TextView note = label(autoNote, 12, sk.faint, false);
            note.setPadding(0, dp(6), 0, 0);
            box.addView(note);
        }
        addSection(box);
    }

    // ---- 新しいフォルダを PC に作る。フォルダ段のカードの中の小さな欄（OS の確認画面を使わない）。
    //   場所＝今選んでいるフォルダ／ホーム（今選んでいるフォルダが候補に無ければホームだけ）・名前はサーバーと同じ決まりでその場で確かめる。
    //   「cli mkdird ok／exists」が来たら、作ったフォルダが候補の行に入るのを待って選んだ状態にする（trySelectMade）。

    private static final long MK_WAIT_MS = 15000;   // 答えを待つ長さ（過ぎたらもう一度押せる）
    private static final long MK_SELECT_MS = 10000;   // 作ったフォルダが候補に入るのを待つ長さ

    private boolean mkOpen;          // 欄を出している
    private boolean mkHome;          // 場所＝ホームを選んでいる（false＝今選んでいるフォルダ・無ければホーム）
    private boolean mkWaiting;       // 頼みを送って答え待ち
    private EditText mkField;        // 名前の欄（作り直しても打った字を残す）
    private String mkSelectPath;     // 作った（有った）フォルダ＝候補に入ったら選ぶ
    private long mkSelectAt;

    private final Runnable mkTimeout = new Runnable() {
        public void run() {
            if (!mkWaiting) return;
            mkWaiting = false;
            lastStructSig = null;
            host.onNote(Msg.t("ncv.pc_silent"));
            host.onRedraw();
        }
    };

    /** 今選んでいるフォルダの短い名前（候補の中に無ければ null＝場所はホームだけ）。 */
    private String selectedDirLabel() {
        Conv.Dirs d = host.cliDirs();
        String cur = host.dir();
        if (d == null || cur == null) return null;
        for (String[] x : d.dirs) if (x[1].equals(cur)) return x[0];
        return null;
    }

    private void startMkdir() {
        if (mkOpen) {   // もう一度押す＝閉じる（キャンセルと同じ）
            mkOpen = false;
            lastStructSig = null;
            host.onRedraw();
            return;
        }
        mkOpen = true;
        mkHome = false;
        if (mkField == null) {
            mkField = new EditText(ctx);
            mkField.setSingleLine(true);
            mkField.setTextSize(TypedValue.COMPLEX_UNIT_SP, 15);
            mkField.setPadding(dp(10), dp(8), dp(10), dp(8));
            mkField.setMinimumHeight(dp(48));
            mkField.setHint(Msg.t("ns.folder_name"));
            mkField.setImeOptions(android.view.inputmethod.EditorInfo.IME_ACTION_DONE);
            if (font != null) mkField.setTypeface(font);
            mkField.setOnEditorActionListener(new TextView.OnEditorActionListener() {
                public boolean onEditorAction(TextView v, int actionId, android.view.KeyEvent event) {
                    if (actionId != android.view.inputmethod.EditorInfo.IME_ACTION_DONE) return false;
                    createFolder();
                    return true;
                }
            });
        }
        lastStructSig = null;
        host.onRedraw();
        mkField.requestFocus();
    }

    private void closeMkdir() {
        mkOpen = false;
        lastStructSig = null;
        host.onRedraw();
    }

    /** 場所の選び肢（今選んでいるフォルダ・ホーム）・名前の欄・「キャンセル」「作成」（フォルダ段のカードの中）。 */
    private void addMkdirRow(final NewConvSkin sk, LinearLayout box) {
        if (mkField.getParent() instanceof ViewGroup) ((ViewGroup) mkField.getParent()).removeView(mkField);
        mkField.setTextColor(sk.fg);
        mkField.setHintTextColor(sk.faint);
        mkField.setBackground(sk.sunkenDrawable(density));
        TextView head = label(Msg.t("ncv.mk_head"), 13, sk.muted, true);
        head.setPadding(0, dp(8), 0, dp(4));
        box.addView(head);
        String selLabel = selectedDirLabel();
        boolean home = mkHome || selLabel == null;
        box.addView(label(Msg.t("ns.location"), 12, sk.faint, false));
        List<View> places = new ArrayList<>();
        if (selLabel != null) {
            TextView a = chip(sk, selLabel, !home, 13);
            a.setOnClickListener(new View.OnClickListener() {
                public void onClick(View v) {
                    mkHome = false;
                    lastStructSig = null;
                    host.onRedraw();
                }
            });
            places.add(a);
        }
        TextView h = chip(sk, Msg.t("ns.home"), home, 13);
        h.setOnClickListener(new View.OnClickListener() {
            public void onClick(View v) {
                mkHome = true;
                lastStructSig = null;
                host.onRedraw();
            }
        });
        places.add(h);
        addWrapped(box, places, dp(4));
        LinearLayout.LayoutParams fl = new LinearLayout.LayoutParams(-1, -2);
        fl.topMargin = dp(8);
        box.addView(mkField, fl);
        TextView what = label(Msg.t("ncv.mk_note"), 12, sk.faint, false);
        what.setPadding(0, dp(4), 0, dp(2));
        box.addView(what);
        LinearLayout r = hRow();
        r.setGravity(Gravity.END | Gravity.CENTER_VERTICAL);
        TextView no = chip(sk, io.github.kobaaiapps.waai.core.Words.CANCEL(), false, 13);
        no.setOnClickListener(new View.OnClickListener() {
            public void onClick(View v) {
                closeMkdir();
            }
        });
        r.addView(no);
        TextView ok = chip(sk, mkWaiting ? Msg.t("ncv.mk_making") : Msg.t("proj.dlg_new_ok"), true, 13);
        if (mkWaiting) ok.setAlpha(0.5f);
        ok.setOnClickListener(new View.OnClickListener() {
            public void onClick(View v) {
                createFolder();
            }
        });
        LinearLayout.LayoutParams ol = new LinearLayout.LayoutParams(-2, -2);
        ol.leftMargin = dp(6);
        r.addView(ok, ol);
        LinearLayout.LayoutParams rl = new LinearLayout.LayoutParams(-1, -2);
        rl.topMargin = dp(6);
        box.addView(r, rl);
    }

    /** 「作成」: 名前をサーバーと同じ決まりで確かめ（だめならその場で一言・送らない）、場所と名前を PC へ頼む。 */
    private void createFolder() {
        if (mkWaiting || mkField == null) return;
        String name = Conv.mkdirTrim(mkField.getText().toString());   // 前後の半角の空白だけ落とす（PC 版・サーバーと同じ）
        boolean home = mkHome || selectedDirLabel() == null;
        String why = Conv.mkdirNameNote(name, home);
        if (why != null) {
            host.onNote(why);
            return;
        }
        if (!host.onMkdir(home ? null : host.dir(), name)) {
            host.onNote(Msg.t("ncv.send_fail"));
            return;
        }
        mkWaiting = true;
        lastStructSig = null;
        root.removeCallbacks(mkTimeout);
        root.postDelayed(mkTimeout, MK_WAIT_MS);
        host.onRedraw();
    }

    /** サーバーの答え（cli mkdird）。自分が頼んだ時だけ読む。ok・exists＝欄を閉じ、候補に入ったら作ったフォルダを選ぶ。それ以外は短い訳を出して欄は開けたまま。 */
    void onMkdird(String word, String path) {
        if (!mkWaiting) return;
        mkWaiting = false;
        root.removeCallbacks(mkTimeout);
        lastStructSig = null;
        String why = Conv.mkdirNote(word);
        if (why != null) {
            host.onNote(why);
            host.onRedraw();
            return;
        }
        mkOpen = false;
        if (mkField != null) mkField.setText("");
        mkSelectPath = path;
        mkSelectAt = android.os.SystemClock.uptimeMillis();
        host.onNote("exists".equals(word) ? Msg.t("ncv.exists") : Msg.t("words.mkdir_ok"));
        host.onRedraw();
    }

    /** 作ったフォルダが候補の行に入っていたら選ぶ（候補の行は mkdird の後に来る）。待ちすぎたら諦める。 */
    private void trySelectMade() {
        String want = mkSelectPath;
        if (want == null) return;
        if (android.os.SystemClock.uptimeMillis() - mkSelectAt > MK_SELECT_MS) {
            mkSelectPath = null;
            return;
        }
        Conv.Dirs d = host.cliDirs();
        if (d == null) return;
        for (String[] x : d.dirs) {
            if (x[1].equals(want)) {
                mkSelectPath = null;
                host.onPickDir(want);
                return;
            }
        }
    }

    // ---- SharedPreferences: プリセット・★お気に入り
    private List<NewConvLogic.Preset> loadPresets() {
        return NewConvLogic.decodePresets(prefs.getString(NewConvLogic.PREF_PRESETS, ""));
    }

    private void savePresets(List<NewConvLogic.Preset> list) {
        prefs.edit().putString(NewConvLogic.PREF_PRESETS, NewConvLogic.encodePresets(list)).apply();
    }

    private void toggleFavoriteDir(String path) {
        List<String> cur = NewConvLogic.decodeStrList(prefs.getString(NewConvLogic.PREF_FAV_DIRS, ""));
        if (cur.contains(path)) cur.remove(path);
        else cur.add(0, path);
        prefs.edit().putString(NewConvLogic.PREF_FAV_DIRS, NewConvLogic.encodeStrList(cur)).apply();
        lastDirSig = null;
    }

    // ---- プリセットの保存・削除はカードの中（OS の確認画面を使わない）。削除は 2 回押し・ボタンは「キャンセル」

    private boolean saving;          // 名前の欄を出している
    private EditText saveField;      // 名前の欄（作り直しても打った字を残す）
    private String delArmedId;       // 「もう一度押すと削除」にしているプリセット（null＝無い）
    private long delArmedAt;         // その 1 回目の時刻（uptime）

    private final Runnable disarm = new Runnable() {
        public void run() {
            disarmDelete();
        }
    };

    private void startSavePreset() {
        if (saving) {   // もう一度押す＝閉じる（キャンセルと同じ）
            saving = false;
            lastStructSig = null;
            host.onRedraw();
            return;
        }
        saving = true;
        String defName = Conv.agentName(host.kind());
        if (host.model() != null) defName += Msg.t("usage.sep") + host.model();
        if (saveField == null) {
            saveField = new EditText(ctx);
            saveField.setSingleLine(true);
            saveField.setTextSize(TypedValue.COMPLEX_UNIT_SP, 15);
            saveField.setPadding(dp(10), dp(8), dp(10), dp(8));
            saveField.setMinimumHeight(dp(48));
            saveField.setHint(Msg.t("ncv.preset_name"));
            saveField.setSelectAllOnFocus(true);
            if (font != null) saveField.setTypeface(font);
        }
        saveField.setText(defName);
        lastStructSig = null;
        host.onRedraw();
        saveField.requestFocus();
    }

    /** 名前の欄と「キャンセル」「保存」（プリセットのカードの中）。 */
    private void addSaveRow(NewConvSkin sk, LinearLayout box) {
        if (saveField.getParent() instanceof ViewGroup) ((ViewGroup) saveField.getParent()).removeView(saveField);
        saveField.setTextColor(sk.fg);
        saveField.setHintTextColor(sk.faint);
        saveField.setBackground(sk.sunkenDrawable(density));
        TextView what = label(Msg.t("ncv.preset_note"), 12, sk.faint, false);
        what.setPadding(0, dp(6), 0, dp(4));
        box.addView(what);
        box.addView(saveField, new LinearLayout.LayoutParams(-1, -2));
        LinearLayout r = hRow();
        r.setGravity(Gravity.END | Gravity.CENTER_VERTICAL);
        TextView no = chip(sk, io.github.kobaaiapps.waai.core.Words.CANCEL(), false, 13);
        no.setOnClickListener(new View.OnClickListener() {
            public void onClick(View v) {
                saving = false;
                lastStructSig = null;
                host.onRedraw();
            }
        });
        r.addView(no);
        TextView ok = chip(sk, Msg.t("objv.save"), true, 13);
        ok.setOnClickListener(new View.OnClickListener() {
            public void onClick(View v) {
                String name = saveField.getText().toString().trim();
                if (name.isEmpty()) {
                    host.onNote(Proj.NAME_EMPTY());
                    return;
                }
                List<NewConvLogic.Preset> list = loadPresets();
                String id = "p" + System.currentTimeMillis();
                list.add(0, new NewConvLogic.Preset(
                        id, name, host.kind(), host.dir(), host.model(), host.effort(), host.perm()));
                savePresets(list);
                saving = false;
                host.onNote(Msg.t("ncv.preset_saved", "name", name));
                host.onRedraw();
            }
        });
        LinearLayout.LayoutParams ol = new LinearLayout.LayoutParams(-2, -2);
        ol.leftMargin = dp(6);
        r.addView(ok, ol);
        LinearLayout.LayoutParams rl = new LinearLayout.LayoutParams(-1, -2);
        rl.topMargin = dp(6);
        box.addView(r, rl);
    }

    private void armDelete(NewConvLogic.Preset pr) {
        delArmedId = pr.id;
        delArmedAt = android.os.SystemClock.uptimeMillis();
        root.removeCallbacks(disarm);
        root.postDelayed(disarm, io.github.kobaaiapps.waai.core.CliKeep.ARM_MAX_MS);
        lastStructSig = null;
        host.onRedraw();
    }

    private void disarmDelete() {
        if (delArmedId == null) return;
        delArmedId = null;
        delArmedAt = 0;
        root.removeCallbacks(disarm);
        lastStructSig = null;
        host.onRedraw();
    }

    private void deletePreset(NewConvLogic.Preset pr) {
        List<NewConvLogic.Preset> list = loadPresets();
        for (int i = list.size() - 1; i >= 0; i--) {
            if (list.get(i).id.equals(pr.id)) list.remove(i);
        }
        savePresets(list);
        delArmedId = null;
        delArmedAt = 0;
        root.removeCallbacks(disarm);
        host.onNote(Msg.t("ncv.preset_deleted", "name", pr.name));
        host.onRedraw();
    }

    // ---- UI 部品ヘルパー
    private LinearLayout cardBox(NewConvSkin sk) {
        LinearLayout box = new LinearLayout(ctx);
        box.setOrientation(LinearLayout.VERTICAL);
        box.setPadding(dp(12), dp(10), dp(12), dp(10));
        box.setBackground(sk.cardDrawable(density));
        return box;
    }

    private void addSection(View v) {
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(-1, -2);
        lp.topMargin = dp(8);
        root.addView(v, lp);
    }

    private LinearLayout hRow() {
        LinearLayout r = new LinearLayout(ctx);
        r.setOrientation(LinearLayout.HORIZONTAL);
        return r;
    }

    private TextView label(String s, int sp, int col, boolean bold) {
        TextView t = new TextView(ctx);
        t.setText(s);
        t.setTextSize(TypedValue.COMPLEX_UNIT_SP, sp);
        t.setTextColor(col);
        if (bold) t.setTypeface(boldFont);
        else if (font != null) t.setTypeface(font);
        return t;
    }

    private TextView chip(NewConvSkin sk, String txt, boolean selected, int sp) {
        TextView t = label(txt, sp, sk.fg, selected);
        t.setGravity(Gravity.CENTER);
        t.setPadding(dp(14), dp(8), dp(14), dp(8));
        t.setMinimumHeight(dp(44));
        t.setBackground(sk.chipDrawable(density, selected));
        return t;
    }

    private void addWrapped(LinearLayout parent, List<View> views, int topMarginPx) {
        if (views.isEmpty()) return;
        int maxW = Math.max(dp(240), ctx.getResources().getDisplayMetrics().widthPixels - dp(64));
        int gap = dp(6);
        LinearLayout cur = hRow();
        int curW = 0;
        boolean firstRow = true;
        for (View v : views) {
            v.measure(View.MeasureSpec.UNSPECIFIED, View.MeasureSpec.UNSPECIFIED);
            int vw = v.getMeasuredWidth();
            if (curW > 0 && curW + gap + vw > maxW) {
                LinearLayout.LayoutParams rl = new LinearLayout.LayoutParams(-1, -2);
                rl.topMargin = firstRow ? topMarginPx : gap;
                parent.addView(cur, rl);
                firstRow = false;
                cur = hRow();
                curW = 0;
            }
            LinearLayout.LayoutParams vl = new LinearLayout.LayoutParams(-2, -2);
            if (curW > 0) vl.leftMargin = gap;
            cur.addView(v, vl);
            curW += (curW > 0 ? gap : 0) + vw;
        }
        if (cur.getChildCount() > 0) {
            LinearLayout.LayoutParams rl = new LinearLayout.LayoutParams(-1, -2);
            rl.topMargin = firstRow ? topMarginPx : gap;
            parent.addView(cur, rl);
        }
    }

    private static boolean eqStr(String a, String b) {
        return a == null ? b == null : a.equals(b);
    }
}
