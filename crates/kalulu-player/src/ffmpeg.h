#include <libavcodec/avcodec.h>
#include <libavformat/avformat.h>
#include <libavutil/channel_layout.h>
#include <libavutil/log.h>
#include <libavutil/opt.h>
#include <libswresample/swresample.h>
#include <libswscale/swscale.h>

// Macro che bindgen non sa leggere.
static const int KALULU_EOF = AVERROR_EOF;
static const int KALULU_INVALID = AVERROR_INVALIDDATA;
