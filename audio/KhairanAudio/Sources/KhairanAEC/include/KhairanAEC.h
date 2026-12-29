// Echo cancellation shared with the Linux and Windows sidecars (WebRTC AEC3), in Rust: `crates/khairan-aec`, which
// `make echo-canceller` builds into `lib/libkhairan_aec.a`. A change here is made there too.
//
// 16 kHz mono Float32. One call at a time for a canceller (`EchoCanceller` holds a lock). Not for the Core Audio IO thread.

#ifndef KHAIRAN_AEC_H
#define KHAIRAN_AEC_H

#include <stddef.h>

typedef struct KhairanAec KhairanAec;

/// NULL when it cannot be made.
KhairanAec *_Nullable khairan_aec_new(void);
void khairan_aec_free(KhairanAec *_Nullable aec);

/// The sound that is played: what is looked for in the microphone.
void khairan_aec_render(KhairanAec *_Nonnull aec, const float *_Nullable samples, size_t count);

/// The microphone without the echo, a little late. The samples stay valid until the next call.
const float *_Nullable khairan_aec_capture(KhairanAec *_Nonnull aec, const float *_Nullable samples, size_t count,
                                           size_t *_Nonnull out_count);

/// The microphone's last samples, not returned yet, as they came. They stay valid until the next call.
const float *_Nullable khairan_aec_waiting(KhairanAec *_Nonnull aec, size_t *_Nonnull out_count);

#endif
