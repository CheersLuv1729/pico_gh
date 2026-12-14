use embassy_rp::{
    pac::Interrupt::PIO0_IRQ_0, peripherals::USB, usb::{Driver as UsbDriver, Endpoint}
};
use embassy_usb::{
    Builder, Config, UsbDevice,
    driver::{Direction, EndpointAddress},
};
use embassy_usb::{
    Handler, UsbVersion,
    class::hid::ReportId,
    control::{InResponse, OutResponse, Recipient, Request, RequestType},
};
use static_cell::StaticCell;

use core::cell::RefCell;

extern crate alloc;
use embassy_usb::class::hid::State as HidState;
use embassy_usb::driver::EndpointIn;

use crate::guitar::{ButtonState, DpadState, GuitarState, StrumState};

pub struct Ps3GhOutputDevice<'a> {
    ep_in: Endpoint<'a, USB, embassy_rp::usb::In>,
    ep_out: Endpoint<'a, USB, embassy_rp::usb::Out>,
    input_report: RefCell<[u8; 27]>,
    // state: HidState<'a>,
}

fn get_dpad_byte(dpad: &DpadState) -> u8 {
    match dpad {
        DpadState::Up => 0x00,
        DpadState::UpRight => 0x01,
        DpadState::Right => 0x02,
        DpadState::DownRight => 0x03,
        DpadState::Down => 0x04,
        DpadState::DownLeft => 0x05,
        DpadState::Left => 0x06,
        DpadState::UpLeft => 0x07,
        DpadState::Neutral => 0x08,
    }
}

const fn report_from_u16(value: u16) -> Result<ReportId, ()> {
    match value >> 8 {
        1 => Ok(ReportId::In(value as u8)),
        2 => Ok(ReportId::Out(value as u8)),
        3 => Ok(ReportId::Feature(value as u8)),
        _ => Err(()),
    }
}

static PS3_GH_VID: u16 = 0x12BA;
static PS3_GH_PID: u16 = 0x0100;

impl<'d> Ps3GhOutputDevice<'d> {
    pub fn create(
        driver: UsbDriver<'d, USB>,
        state: &'d mut HidState<'d>,
        config_descriptor_buf: &'d mut [u8],
        bos_descriptor_buf: &'d mut [u8],
        msos_descriptor_buf: &'d mut [u8],
        control_buf_buf: &'d mut [u8],
    ) -> (UsbDevice<'d, UsbDriver<'d, USB>>, Self) {
        // Create embassy-usb Config
        let mut config = Config::new(PS3_GH_VID, PS3_GH_PID);
        config.manufacturer = Some("RedOctane MIDI Drum");
        config.product = Some("Pico for Playstation (R) 3");
        config.serial_number = None; //Some("1.0");//+9Some("1.0");
        config.max_power = 50;
        config.max_packet_size_0 = 64;
        config.bcd_usb = UsbVersion::TwoOne;
        config.device_release = 0x0108;

        config.device_class = 0x00;
        config.device_sub_class = 0x00;
        config.device_protocol = 0x00;
        config.composite_with_iads = false;

        let mut builder = Builder::new(
            driver,
            config,
            config_descriptor_buf,
            bos_descriptor_buf,
            msos_descriptor_buf,
            control_buf_buf,
        );

        let config = embassy_usb::class::hid::Config {
            report_descriptor: &PS3_GH_HID_DESCRIPTOR,
            request_handler: None,
            poll_ms: 60,
            max_packet_size: 64,
        };

        let mut func_builder = builder.function(USB_CLASS_HID, 0x00, 0x00);
        let mut itf_builder = func_builder.interface();
        let itf_num = itf_builder.interface_number();
        let mut alt = itf_builder.alt_setting(USB_CLASS_HID, 0x00, 0x00, None);

        alt.descriptor(
            0x21,
            &[
                0x10,
                0x01,
                0x00,
                0x01,
                0x22,
                (PS3_GH_HID_DESCRIPTOR.len() & 0xFF) as u8,
                (PS3_GH_HID_DESCRIPTOR.len() >> 8 & 0xFF) as u8,
            ],
        );

        let ep_in =
            alt.endpoint_interrupt_in(Some(EndpointAddress::from_parts(1, Direction::In)), 64, 4);

        let ep_out =
            alt.endpoint_interrupt_out(Some(EndpointAddress::from_parts(2, Direction::Out)), 64, 4);

        drop(func_builder);

        let input_report = RefCell::new([0x00; 27]);

        static HANDLER_CELL: StaticCell<Ps3GhHandler> = StaticCell::new();
        let handler = HANDLER_CELL.init(Ps3GhHandler {
            ef_byte: 0x00,
            input_report: input_report.clone(),
        });
        builder.handler(handler);

        let usb = builder.build();

        (
            usb,
            Self {
                ep_in: ep_in,
                ep_out: ep_out,
                input_report: input_report,
                // state: state
            },
        )
    }

    pub async fn send_report(&mut self, gamepad: &GuitarState) {
        let mut data: [u8; 27] = [0; 27];

        if gamepad.upper_frets[0] == ButtonState::Pressed
            || gamepad.lower_frets[0] == ButtonState::Pressed
        {
            data[0] |= 1 << 1;
        }
        if gamepad.upper_frets[1] == ButtonState::Pressed
            || gamepad.lower_frets[1] == ButtonState::Pressed
        {
            data[0] |= 1 << 2;
        }
        if gamepad.upper_frets[2] == ButtonState::Pressed
            || gamepad.lower_frets[2] == ButtonState::Pressed
        {
            data[0] |= 1 << 0;
        }
        if gamepad.upper_frets[3] == ButtonState::Pressed
            || gamepad.lower_frets[3] == ButtonState::Pressed
        {
            data[0] |= 1 << 3;
        }
        if gamepad.upper_frets[4] == ButtonState::Pressed
            || gamepad.lower_frets[4] == ButtonState::Pressed
        {
            data[0] |= 1 << 4;
        }

        if gamepad.select == ButtonState::Pressed {
            data[1] |= 1 << 0
        }
        if gamepad.start == ButtonState::Pressed {
            data[1] |= 1 << 1
        }
        if gamepad.home == ButtonState::Pressed {
            data[1] |= 1 << 4
        }

        match gamepad.strum {
            StrumState::Up => data[2] = get_dpad_byte(&DpadState::Up),
            StrumState::Down => data[2] = get_dpad_byte(&DpadState::Down),
            StrumState::Neutral => data[2] = get_dpad_byte(&gamepad.dpad),
        }

        // 0 1, 4, 5

        // -0.153 

        // min = -5013
        // max = 32767

        // min = 27665
        // max = 65535

        let map = |in_minmax: (u16, u16), out_minmax: (u16, u16), val: u16| -> u16{
            let (in_min, in_max) = in_minmax;
            let (out_min, out_max) = out_minmax;
            let in_range = in_max - in_min;
            let out_range = out_max - out_min;

            if val < in_min
            {
                return out_min;
            }
            if val > in_max
            {
                return out_max;
            }

            let out = (((val - in_min) as u32 * out_range as u32) / in_range as u32 + out_min as u32);
            if out < out_min as u32
            {
                out_min 
            }
            else if out > out_max as u32{
                out_max
            }
            else {
                out as u16
            }
        };

        let whammy = map((27665, 65535), (0, 127), gamepad.whammy);


        let raw_tilt = map((16384, 49152), (512, 1023), gamepad.tilt.wrapping_sub(i16::MIN) as u16);

        data[3] = 0x80;
        data[4] = 0x80;
        data[5] = 0x80 + whammy as u8;
        data[6] = if (raw_tilt > (1024 - 48)) { 0x40 } else { 0xC0 };


        // 12 1 Byte Values
        // data[7..=18]

        // 4 2 Byte values
        // data[19..20]
        // data[21..22]
        // data[23..24]
        // data[25..26]


        // let tilt = if (tilt > (1024 - 48)) { (386 - (tilt - (1024 - 48)))} else {tilt};
        let tilt = if (raw_tilt > (1024 - 48)) { 256 } else { 768 };

        data[20] = (tilt >> 8 & 0xFF) as u8;
        data[19] = (tilt & 0xFF) as u8;

        // data[21] = if gamepad.upper_frets[1] == ButtonState::Pressed
        //     || gamepad.lower_frets[1] == ButtonState::Pressed { 0xFF } else { 0x00 };
        // data[22] = if gamepad.upper_frets[1] == ButtonState::Pressed
        //     || gamepad.lower_frets[1] == ButtonState::Pressed { 0x03 } else { 0x00 };

        
        // data[23] = if gamepad.upper_frets[2] == ButtonState::Pressed
        //     || gamepad.lower_frets[2] == ButtonState::Pressed { 0xFF } else { 0x00 };
        // data[24] = if gamepad.upper_frets[2] == ButtonState::Pressed
        //     || gamepad.lower_frets[2] == ButtonState::Pressed { 0x03 } else { 0x00 };

        
        // data[25] = if gamepad.upper_frets[3] == ButtonState::Pressed
        //     || gamepad.lower_frets[3] == ButtonState::Pressed { 0xFF } else { 0x00 };
        // data[26] = if gamepad.upper_frets[3] == ButtonState::Pressed
        //     || gamepad.lower_frets[3] == ButtonState::Pressed { 0x03 } else { 0x00 };

        // data[4+i] = if gamepad.upper_frets[1] == ButtonState::Pressed
        //     || gamepad.lower_frets[1] == ButtonState::Pressed { 0xFF } else { 0x80 };
        // data[5+i] = if gamepad.upper_frets[2] == ButtonState::Pressed
        //     || gamepad.lower_frets[2] == ButtonState::Pressed { 0xFF } else { 0x80 };
        // data[6+i] = if gamepad.upper_frets[3] == ButtonState::Pressed
        //     || gamepad.lower_frets[3] == ButtonState::Pressed { 0xFF } else { 0x80 };


        // data[19] = 0xf7;
        // data[20] = 0x01;
        // data[21] = 0x00;
        // data[22] = 0x02;
        // data[23] = 0xcb;
        // data[24] = 0x01;
        // data[25] = 0x00;
        // data[26] = 0x02;

        self.input_report.borrow_mut().copy_from_slice(&data);

        let _ = self.ep_in.write(&data).await;
    }
}

/*


// HAT report (4 bits)
#define PS3_HAT_UP        0x00
#define PS3_HAT_UPRIGHT   0x01
#define PS3_HAT_RIGHT     0x02
#define PS3_HAT_DOWNRIGHT 0x03
#define PS3_HAT_DOWN      0x04
#define PS3_HAT_DOWNLEFT  0x05
#define PS3_HAT_LEFT      0x06
#define PS3_HAT_UPLEFT    0x07
#define PS3_HAT_NOTHING   0x08
*/
struct Ps3GhHandler {
    ef_byte: u8,
    input_report: RefCell<[u8; 27]>,
}

impl Handler for Ps3GhHandler {
    fn reset(&mut self) {}

    fn control_out(&mut self, req: Request, data: &[u8]) -> Option<OutResponse> {
        match req.request {
            HID_REQ_SET_IDLE => Some(OutResponse::Accepted),
            HID_REQ_SET_REPORT =>
            // report type
            {
                match report_from_u16(req.value) {
                    Ok(report_id) => match report_id {
                        ReportId::Feature(id) => match id {
                            0xEF => {
                                self.ef_byte = data[6];
                                Some(OutResponse::Accepted)
                            }
                            _ => Some(OutResponse::Rejected),
                        },
                        ReportId::Out(_) => Some(OutResponse::Accepted),
                        ReportId::In(_) => Some(OutResponse::Accepted),
                    },
                    Err(_) => Some(OutResponse::Rejected),
                }
            }
            HID_REQ_SET_PROTOCOL => {
                if req.value == 1 {
                    Some(OutResponse::Accepted)
                } else {
                    Some(OutResponse::Rejected) // UNSUPPORTED: Boot Protocol
                }
            }
            _ => Some(OutResponse::Rejected),
        }
    }

    fn control_in<'a>(&'a mut self, req: Request, buf: &'a mut [u8]) -> Option<InResponse<'a>> {
        //  if req.index != self.if_num.0 as u16 {
        //         return None;
        //     }

        match req.request {
            HID_REQ_GET_REPORT => {
                return match report_from_u16(req.value) {
                    Ok(report) => match report {
                        ReportId::In(_) => {
                            buf[0..27].copy_from_slice(&*self.input_report.borrow());
                            Some(InResponse::Accepted(&buf[0..27]))
                        }
                        ReportId::Out(_) => Some(InResponse::Rejected),
                        ReportId::Feature(f_id) => match f_id {
                            0x00 => Some(InResponse::Accepted(&OUTPUT_PS3_ALT_0X00)),

                            _ => Some(InResponse::Rejected),
                        },
                    },
                    Err(_) => Some(InResponse::Rejected),
                };
            }
            _ => {} // HID_REQ_GET_IDLE => {
                    //     if let Some(handler) = self.request_handler.as_mut() {
                    //         let id = req.value as u8;
                    //         let id = (id != 0).then_some(ReportId::In(id));
                    //         if let Some(dur) = handler.get_idle_ms(id) {
                    //             let dur = u8::try_from(dur / 4).unwrap_or(0);
                    //             buf[0] = dur;
                    //             Some(InResponse::Accepted(&buf[0..1]))
                    //         } else {
                    //             Some(InResponse::Rejected)
                    //         }
                    //     } else {
                    //         Some(InResponse::Rejected)
                    //     }
                    // }
                    // HID_REQ_GET_PROTOCOL => {
                    //     // UNSUPPORTED: Boot Protocol
                    //     buf[0] = 1;
                    //     Some(InResponse::Accepted(&buf[0..1]))
                    // }
        }

        match (req.request_type, req.recipient) {
            (RequestType::Standard, Recipient::Interface) => match req.request {
                Request::GET_DESCRIPTOR => match (req.value >> 8) as u8 {
                    HID_DESC_DESCTYPE_HID_REPORT => {
                        Some(InResponse::Accepted(&PS3_GH_HID_DESCRIPTOR))
                    }
                    HID_DESC_DESCTYPE_HID => Some(InResponse::Accepted(&[
                        0x09,
                        0x21,
                        0x10,
                        0x01,
                        0x00,
                        0x01,
                        0x22,
                        (137 & 0xFF) as u8,
                        (137 >> 8 & 0xFF) as u8,
                    ])),
                    _ => Some(InResponse::Rejected),
                },

                _ => Some(InResponse::Rejected),
            },
            (RequestType::Class, Recipient::Interface) => None,
            _ => None,
        }
    }
}

const PS3_GH_HID_DESCRIPTOR: [u8; 137] = [
    0x05, 0x01, // Usage Page (Generic Desktop Ctrls)
    0x09, 0x05, // Usage (Game Pad)
    0xA1, 0x01, // Collection (Application)
    0x15, 0x00, //   Logical Minimum (0)
    0x25, 0x01, //   Logical Maximum (1)
    0x35, 0x00, //   Physical Minimum (0)
    0x45, 0x01, //   Physical Maximum (1)
    0x75, 0x01, //   Report Size (1)
    0x95, 0x0D, //   Report Count (13)
    0x05, 0x09, //   Usage Page (Button)
    0x19, 0x01, //   Usage Minimum (0x01)
    0x29, 0x0D, //   Usage Maximum (0x0D)
    0x81, 0x02, //   Input (Data,Var,Abs,No Wrap,Linear,Preferred State,No Null Position)
    0x95, 0x03, //   Report Count (3)
    0x81, 0x01, //   Input (Const,Array,Abs,No Wrap,Linear,Preferred State,No Null Position)
    0x05, 0x01, //   Usage Page (Generic Desktop Ctrls)
    0x25, 0x07, //   Logical Maximum (7)
    0x46, 0x3B, 0x01, //   Physical Maximum (315)
    0x75, 0x04, //   Report Size (4)
    0x95, 0x01, //   Report Count (1)
    0x65, 0x14, //   Unit (System: English Rotation, Length: Centimeter)
    0x09, 0x39, //   Usage (Hat switch)
    0x81, 0x42, //   Input (Data,Var,Abs,No Wrap,Linear,Preferred State,Null State)
    0x65, 0x00, //   Unit (None)
    0x95, 0x01, //   Report Count (1)
    0x81, 0x01, //   Input (Const,Array,Abs,No Wrap,Linear,Preferred State,No Null Position)
    0x26, 0xFF, 0x00, //   Logical Maximum (255)
    0x46, 0xFF, 0x00, //   Physical Maximum (255)
    0x09, 0x30, //   Usage (X)
    0x09, 0x31, //   Usage (Y)
    0x09, 0x32, //   Usage (Z)
    0x09, 0x35, //   Usage (Rz)
    0x75, 0x08, //   Report Size (8)
    0x95, 0x04, //   Report Count (4)
    0x81, 0x02, //   Input (Data,Var,Abs,No Wrap,Linear,Preferred State,No Null Position)
    0x06, 0x00, 0xFF, //   Usage Page (Vendor Defined 0xFF00)
    0x09, 0x20, //   Usage (0x20)
    0x09, 0x21, //   Usage (0x21)
    0x09, 0x22, //   Usage (0x22)
    0x09, 0x23, //   Usage (0x23)
    0x09, 0x24, //   Usage (0x24)
    0x09, 0x25, //   Usage (0x25)
    0x09, 0x26, //   Usage (0x26)
    0x09, 0x27, //   Usage (0x27)
    0x09, 0x28, //   Usage (0x28)
    0x09, 0x29, //   Usage (0x29)
    0x09, 0x2A, //   Usage (0x2A)
    0x09, 0x2B, //   Usage (0x2B)
    0x95, 0x0C, //   Report Count (12)
    0x81, 0x02, //   Input (Data,Var,Abs,No Wrap,Linear,Preferred State,No Null Position)
    0x0A, 0x21, 0x26, //   Usage (0x2621)
    0x95, 0x08, //   Report Count (8)
    0xB1,
    0x02, //   Feature (Data,Var,Abs,No Wrap,Linear,Preferred State,No Null Position,Non-volatile)
    0x0A, 0x21, 0x26, //   Usage (0x2621)
    0x91,
    0x02, //   Output (Data,Var,Abs,No Wrap,Linear,Preferred State,No Null Position,Non-volatile)
    0x26, 0xFF, 0x03, //   Logical Maximum (1023)
    0x46, 0xFF, 0x03, //   Physical Maximum (1023)
    0x09, 0x2C, //   Usage (0x2C)
    0x09, 0x2D, //   Usage (0x2D)
    0x09, 0x2E, //   Usage (0x2E)
    0x09, 0x2F, //   Usage (0x2F)
    0x75, 0x10, //   Report Size (16)
    0x95, 0x04, //   Report Count (4)
    0x81, 0x02, //   Input (Data,Var,Abs,No Wrap,Linear,Preferred State,No Null Position)
    0xC0, // End Collection

          // 137 bytes
];

const USB_CLASS_HID: u8 = 0x03;
const USB_SUBCLASS_NONE: u8 = 0x00;
const USB_PROTOCOL_NONE: u8 = 0x00;

// HID
const HID_DESC_DESCTYPE_HID: u8 = 0x21;
const HID_DESC_DESCTYPE_HID_REPORT: u8 = 0x22;
const HID_DESC_SPEC_1_10: [u8; 2] = [0x10, 0x01];
const HID_DESC_COUNTRY_UNSPEC: u8 = 0x00;

const HID_REQ_SET_IDLE: u8 = 0x0a;
const HID_REQ_GET_IDLE: u8 = 0x02;
const HID_REQ_GET_REPORT: u8 = 0x01;
const HID_REQ_SET_REPORT: u8 = 0x09;
const HID_REQ_GET_PROTOCOL: u8 = 0x03;
const HID_REQ_SET_PROTOCOL: u8 = 0x0b;

const HID_REPORT_TYPE_INPUT: u8 = 1;
const HID_REPORT_TYPE_OUTPUT: u8 = 2;
const HID_REPORT_TYPE_FEATURE: u8 = 3;

// // unknown
// static OUTPUT_PS3_0X01: [u8; 64] = [
//     0x01,
//     0x01, 0x04, 0x00, 0x0b, 0x0c, 0x01, 0x02, 0x18,
//     0x18, 0x18, 0x18, 0x09, 0x0a, 0x10, 0x11, 0x12,
//     0x13, 0x00, 0x00, 0x00, 0x00, 0x04, 0x00, 0x02,
//     0x02, 0x02, 0x02, 0x00, 0x00, 0x00, 0x04, 0x04,
//     0x04, 0x04, 0x00, 0x00, 0x04, 0x00, 0x01, 0x02,
//     0x07, 0x00, 0x17, 0x00, 0x00, 0x00, 0x00, 0x00,
//     0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
//     0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00
// ];
// same idea as above, but for non DS3 controllers
static OUTPUT_PS3_ALT_0X00: [u8; 8] = [0x21, 0x26, 0x01, 0x06, 0x00, 0x00, 0x00, 0x00];

// // same idea as above, but for non DS3 controllers
// static OUTPUT_PS3_ALT_0X01: [u8; 8] = [
//     0x21, 0x26, 0x07, 0x00, 0x00, 0x00, 0x00, 0x00,
// ];

// // calibration data
// static OUTPUT_PS3_0XEF: [u8; 48] = [
//     0xef, 0x04, 0x00, 0x0b, 0x03, 0x01, 0xa0, 0x00,
//     0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
//     0x01, 0xff, 0x01, 0xff, 0x01, 0xff, 0x01, 0xff,
//     0x01, 0xff, 0x01, 0xff, 0x01, 0xff, 0x01, 0xff,
//     0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
//     0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x06,
// ];

// // unknown
// static OUTPUT_PS3_0XF5: [u8; 64] = [
//     0xF5,
//     0x00, 0x01, 0x02, 0x03, 0x04, 0x05, 0x06, // host address - must match 0xf2
//     0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
//     0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
//     0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
//     0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
//     0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
//     0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
//     0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00
// ];

// // unknown
// static OUTPUT_PS3_0XF7: [u8; 64] = [
//     0x02, 0x01, 0xf8, 0x02, 0xe2, 0x01, 0x05, 0xff,
//     0x04, 0x03, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
//     0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
//     0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
//     0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
//     0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
//     0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
//     0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00
// ];

// // unknown
// static OUTPUT_PS3_0XF8: [u8; 64] = [
//     0xf8,
//     0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
//     0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
//     0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
//     0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
//     0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
//     0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
//     0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
//     0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00
// ];
