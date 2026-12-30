#include <errno.h>
#include <libavcodec/avcodec.h>
#include <libavformat/avformat.h>
#include <libavutil/channel_layout.h>
#include <libavutil/log.h>
#include <libavutil/opt.h>
#include <libswresample/swresample.h>
#include <libswscale/swscale.h>

// Macro che bindgen non sa leggere. I numeri degli errori di sistema cambiano da un sistema all'altro.
static const int KALULU_EOF = AVERROR_EOF;
static const int KALULU_INVALID = AVERROR_INVALIDDATA;
static const int KALULU_AGAIN = AVERROR(EAGAIN);
static const int KALULU_IO = AVERROR(EIO);
