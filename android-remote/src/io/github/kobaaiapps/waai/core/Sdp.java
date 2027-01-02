package io.github.kobaaiapps.waai.core;

import java.nio.charset.StandardCharsets;

/**
 * Android が HID の機器として登録する時に作る SDP の記録の大きさを見積もる（1.9・Android に頼らない・試験で使う）。
 * ★ 以前の版で Bluetooth の道を BLE の HID（core/Hogp）に替えた＝アプリはもう使っていない（昔ながらの道へ戻す時の控え・試験だけが読む）。
 *
 * X7 の logcat に「HID_DevAddRecord: failed to complete SDP record」＝タッチパッド付きの形（539 バイト）が記録に入りきらなかった。
 * 数え方の根拠（AOSP packages/modules/Bluetooth・2026-11 の main を読んだ）:
 * - system/stack/hid/hidd_api.cc の HID_DevAddRecord が、次の順に SDP_Add… で1つの記録へ欄を足す:
 *   Service Class ID List（UUID 1つ）・Protocol Descriptor List（L2CAP＋PSM・HIDP）・Language Base（3 つの UINT16）・
 *   Additional Protocol Descriptor List（L2CAP＋PSM・HIDP）・Service Name・Service Description・Provider Name（文字＋終わりの 0）・
 *   Profile Descriptor List（UUID＋版）・HID の Release Number（2）・Parser Version（2）・Subclass（1）・Country Code（1）・Virtual Cable（1）・
 *   Reconnect Initiate（1）・HID Descriptor List（報告の形＋頭 8＝255 を超える時）・Language ID Base List・Battery Power（1）・Remote Wake（1）・
 *   Normally Connectable（1）・Boot Device（1）・Profile Version（2）・Browse Group List（UUID 1つ）。
 * - system/stack/sdp/sdp_db.cc の SDP_AddAttributeToRecord が、各欄の値を記録の置き場（pad）に詰め、
 *   「free_pad_ptr + attr_len >= SDP_MAX_PAD_LEN」で断る（ちょうどでも断る）。文字の欄だけは切って入れ、ほかの欄は入れずに false。
 *   各関数が置き場に書く長さ: Service Class ID List＝UUID ごとに 3・Protocol List＝リストごとに頭 2＋要素ごとに 2＋3（UUID）＋引数ごとに 3・
 *   Language Base＝9・Profile Descriptor List＝8・UUID の並び＝UUID ごとに 3。
 * - SDP_MAX_PAD_LEN＝600 は推測（手元の知識・bt_target.h の既定）。記録には欄の値だけが置き場に入る＝欄の id・型の分は置き場に入らない（推測）。
 * 分からない所は大きめに数える（Protocol List の頭・Language ID Base List は 8）。
 */
public final class Sdp {
    private Sdp() {}

    public static final int MAX_PAD_LEN = 600;   // 推測（上の注）

    /** 記録の置き場に入る値の合計（バイト）。これが MAX_PAD_LEN 未満なら入る。 */
    public static int recordLen(String name, String description, String provider, int descriptorLen) {
        int n = 0;
        n += 3;                                   // Service Class ID List（HID の UUID 16 ビット）
        n += 2 + (2 + 3 + 3) + (2 + 3);           // Protocol Descriptor List: リストの頭・L2CAP（＋PSM）・HIDP
        n += 9;                                   // Language Base Attribute ID List
        n += 2 + 2 + (2 + 3 + 3) + (2 + 3);       // Additional Protocol Descriptor List（外の頭も大きめに）
        n += utf8(name) + 1;                      // Service Name（strlen＋1）
        n += utf8(description) + 1;               // Service Description
        n += utf8(provider) + 1;                  // Provider Name
        n += 8;                                   // Profile Descriptor List
        n += 2 + 2 + 1 + 1 + 1 + 1;               // Release・Parser Version・Subclass・Country・Virtual Cable・Reconnect Initiate
        n += descriptorLen + (descriptorLen > 255 ? 5 : 4) + 3;   // HID Descriptor List（buf_len＝seq_len＋3・seq_len＝頭 5/4＋形）
        n += 8;                                   // HID Language ID Base List（lang_buf[8]）
        n += 1 + 1 + 1 + 1;                       // Battery Power・Remote Wake・Normally Connectable・Boot Device
        n += 2;                                   // HID Profile Version
        n += 3;                                   // Browse Group List（UUID 1つ）
        return n;
    }

    /**
     * Android 15 までの hidd_api.cc の HID_DevAddRecord は、HID Descriptor List の長さを1バイトで書く
     * （uint8_t seq_len = 4 + desc_len・TEXT は SIZE_IN_NEXT_BYTE＝android13/14/15-release を読んだ）。
     * 形が 251 バイトを超えると長さが 256 で折り返して壊れた記録になる（logcat の「len 1014 exceeds SDP_MAX_ATTR_LEN」・Windows は HID の口を作らない）。
     * Android 16（X7 で通った）は 255 を超える時の頭を書く。どの版も SDP_MAX_ATTR_LEN は 400・SDP_MAX_PAD_LEN は 600。
     */
    public static final int OLD_DESC_MAX = 251;
    public static final int WIDE_DESC_SDK = 36;   // Android 16

    /** この Android の版で、この長さの報告の形を登録できるか。 */
    public static boolean fits(int sdk, int descriptorLen) {
        if (sdk < WIDE_DESC_SDK && descriptorLen > OLD_DESC_MAX) return false;
        return room(NAME, DESCRIPTION, PROVIDER, descriptorLen) > 0;
    }

    /** 余り（MAX_PAD_LEN − 合計）。0 以下なら入らない（ちょうどでも断られる）。 */
    public static int room(String name, String description, String provider, int descriptorLen) {
        return MAX_PAD_LEN - recordLen(name, description, provider, descriptorLen);
    }

    static int utf8(String s) {
        return s == null ? 0 : s.getBytes(StandardCharsets.UTF_8).length;
    }

    // 登録に使う文字（BtHid と同じ・試験で数える）。名前は Windows の「Bluetooth とデバイス」に出る＝「手元」のまま。
    public static final String NAME = "手元";
    /** 1.9: 説明は短い英字（前は「PC のマウスとキー」＝UTF-8 で 24 バイト）。 */
    public static final String DESCRIPTION = "Remote";
    public static final String PROVIDER = "waai";
}
