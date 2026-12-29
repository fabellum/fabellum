// Subset of upstream bindgen output used by the CoreAudio backend.
pub type AudioFormatID = u32;
pub type AudioFormatFlags = u32;
pub type OSStatus = i32;
pub type SMPTETimeType = u32;
pub type SMPTETimeFlags = u32;
pub type AudioTimeStampFlags = u32;
pub type CFRunLoopRef = *mut ::std::os::raw::c_void;
pub type CFStringRef = *mut ::std::os::raw::c_void;
pub type AudioQueueRef = *mut ::std::os::raw::c_void;
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct AudioStreamBasicDescription {
    pub m_sample_rate: f64,
    pub m_format_id: AudioFormatID,
    pub m_format_flags: AudioFormatFlags,
    pub m_bytes_per_packet: u32,
    pub m_frames_per_packet: u32,
    pub m_bytes_per_frame: u32,
    pub m_channels_per_frame: u32,
    pub m_bits_per_channel: u32,
    pub m_reserved: u32,
}
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct AudioStreamPacketDescription {
    pub m_start_offset: i64,
    pub m_variable_frames_in_packet: u32,
    pub m_data_byte_size: u32,
}
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct SMPTETime {
    pub m_subframes: i16,
    pub m_subframe_divisor: i16,
    pub m_counter: u32,
    pub m_type: SMPTETimeType,
    pub m_flags: SMPTETimeFlags,
    pub m_hours: i16,
    pub m_minutes: i16,
    pub m_seconds: i16,
    pub m_frames: i16,
}
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct AudioTimeStamp {
    pub m_sample_time: f64,
    pub m_host_time: u64,
    pub m_rate_scalar: f64,
    pub m_word_clock_time: u64,
    pub m_smptetime: SMPTETime,
    pub m_flags: AudioTimeStampFlags,
    pub m_reserved: u32,
}
#[repr(C)]
#[derive(Debug, Copy, Clone)]
pub struct AudioQueueBuffer {
    pub m_audio_data_bytes_capacity: u32,
    pub m_audio_data: *mut ::std::os::raw::c_void,
    pub m_audio_data_byte_size: u32,
    pub m_user_data: *mut ::std::os::raw::c_void,
    pub m_packet_description_capacity: u32,
    pub m_packet_descriptions: *mut AudioStreamPacketDescription,
    pub m_packet_description_count: u32,
}
pub type AudioQueueBufferRef = *mut AudioQueueBuffer;
pub type AudioQueueOutputCallback = ::std::option::Option<
    unsafe extern "C" fn(
        user_data: *mut ::std::os::raw::c_void,
        in_aq: AudioQueueRef,
        in_buffer: AudioQueueBufferRef,
    ),
>;
extern "C" {
    pub fn AudioQueueNewOutput(
        in_format: *const AudioStreamBasicDescription,
        in_callback_proc: AudioQueueOutputCallback,
        in_user_data: *mut ::std::os::raw::c_void,
        in_callback_run_loop: CFRunLoopRef,
        in_callback_run_loop_mode: CFStringRef,
        in_flags: u32,
        out_aq: *mut AudioQueueRef,
    ) -> OSStatus;
}
extern "C" {
    pub fn AudioQueueAllocateBuffer(
        in_aq: AudioQueueRef,
        in_buffer_byte_size: u32,
        out_buffer: *mut AudioQueueBufferRef,
    ) -> OSStatus;
}
extern "C" {
    pub fn AudioQueueEnqueueBuffer(
        in_aq: AudioQueueRef,
        in_buffer: AudioQueueBufferRef,
        in_num_packet_descs: u32,
        in_packet_descs: *const AudioStreamPacketDescription,
    ) -> OSStatus;
}
extern "C" {
    pub fn AudioQueueStart(in_aq: AudioQueueRef, in_start_time: *const AudioTimeStamp) -> OSStatus;
}
