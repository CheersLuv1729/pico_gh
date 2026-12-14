use embassy_rp::gpio::{Input, Level};
use embassy_time::Instant;

use crate::debounce;





pub struct DebouncedInput<'d>
{
    pub input: Input<'d>,
    pub debounce: embassy_time::Duration,
    
    current_state: Level,
    last_update: Instant,

}


impl<'d> DebouncedInput<'d> {
    
    pub fn new(input: Input<'d>, debounce: embassy_time::Duration) -> Self
    {

        Self { 
            current_state: input.get_level(), 
            input, 
            debounce, 
            last_update: Instant::now() 
        }
        
    }

    fn update(&mut self)
    {
        let time = Instant::now();
        let new_state = self.input.get_level();
        if new_state != self.current_state
        {
            if time.duration_since(self.last_update) > self.debounce
            {
                self.last_update = time;
                self.current_state = new_state;
            }

        }

    }

    pub fn is_high(&mut self) -> bool {
        self.update();
        self.current_state == Level::High
    }

    pub fn is_low(&mut self) -> bool {
        self.update();
        self.current_state == Level::Low
    }
}

