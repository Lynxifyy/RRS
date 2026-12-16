package dev.rrs.studio

/**
 * The Rust side of the app. Every frame the app shows or records is produced
 * by `rrs-core` through these calls.
 */
object Native {
    init {
        System.loadLibrary("rrs_android_bridge")
    }

    external fun version(): String

    /** The built-in demo scene collection, as JSON. */
    external fun demoCollection(): String

    /** `{"name":…,"canvas":{…},"scenes":[…],"problems":[…]}` */
    external fun scenes(json: String): String

    /** RGBA8888 for `scene` at time `t` seconds. */
    external fun renderRgba(json: String, scene: String, t: Double, width: Int, height: Int): ByteArray?

    /** Planar I420 (Y, U, V) for MediaCodec. */
    external fun renderI420(json: String, scene: String, t: Double, width: Int, height: Int): ByteArray?

    /** Fade from `from` to `to`; `progress` is 0..1. */
    external fun renderTransition(
        json: String,
        from: String,
        to: String,
        progress: Double,
        t: Double,
        width: Int,
        height: Int
    ): ByteArray?

    external fun savePng(
        json: String,
        scene: String,
        t: Double,
        width: Int,
        height: Int,
        path: String
    ): Boolean

    external fun validate(json: String): String
}
