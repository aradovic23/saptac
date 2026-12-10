#import <AVFoundation/AVFoundation.h>

// Called on the transcription worker. Synchronous track inspection also
// works on the app's minimum supported macOS version.
#pragma clang diagnostic push
#pragma clang diagnostic ignored "-Wdeprecated-declarations"
double saptac_video_audio_start(const char *path) {
    @autoreleasepool {
        NSURL *url = [NSURL fileURLWithFileSystemRepresentation:path
                                                  isDirectory:NO
                                                relativeToURL:nil];
        AVURLAsset *asset = [AVURLAsset URLAssetWithURL:url
                                               options:@{AVURLAssetPreferPreciseDurationAndTimingKey: @YES}];
        if ([asset tracksWithMediaType:AVMediaTypeVideo].count == 0) {
            return 0;
        }

        AVAssetTrack *audio = [asset tracksWithMediaType:AVMediaTypeAudio].firstObject;
        if (audio == nil) {
            return 0;
        }

        // A leading empty edit delays playback but afconvert omits it from
        // the WAV. Use the first actual audio segment's presentation time.
        for (AVAssetTrackSegment *segment in audio.segments) {
            if (!segment.isEmpty) {
                return CMTimeGetSeconds(segment.timeMapping.target.start);
            }
        }
        return CMTimeGetSeconds(audio.timeRange.start);
    }
}
#pragma clang diagnostic pop
