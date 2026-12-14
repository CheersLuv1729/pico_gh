#![no_std]
#![no_main]

use embassy_executor::Spawner;
use embassy_rp::rom_data::reboot;
use embassy_time::Timer;
use shared::gh_main;

#[embassy_executor::main]
async fn main(spawner: Spawner) {
    gh_main::main(spawner, ||{reboot(0x0102, 10, 0, 0);}).await;
}
