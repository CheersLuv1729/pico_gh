#![no_std]
#![no_main]

use core::{future, pin};

use embassy_executor::Spawner;
use embassy_rp::rom_data::reset_to_usb_boot;

use embassy_usb::class::hid::State as HidState;
use shared::gh_main;

#[embassy_executor::main]
async fn main(spawner: Spawner) {
    gh_main::main(spawner, || reset_to_usb_boot(0, 0)).await;
}
