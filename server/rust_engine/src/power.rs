//! Three-bowl power accounting for the assigned-faction base profile.

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct Power {
    pub one: u32,
    pub two: u32,
    pub three: u32,
}

impl Power {
    pub fn total(self) -> u64 {
        u64::from(self.one) + u64::from(self.two) + u64::from(self.three)
    }

    pub fn gain(&mut self, amount: u32) -> Result<u32, &'static str> {
        let first = self.one.min(amount);
        let intermediate = u64::from(self.two) + u64::from(first);
        let second = u64::from(amount - first).min(intermediate) as u32;
        let two =
            u32::try_from(intermediate - u64::from(second)).map_err(|_| "bowl two overflow")?;
        let three = self
            .three
            .checked_add(second)
            .ok_or("bowl three overflow")?;
        *self = Self {
            one: self.one - first,
            two,
            three,
        };
        Ok(first + second)
    }

    pub fn spend(&mut self, amount: u32) -> Result<(), &'static str> {
        let three = self
            .three
            .checked_sub(amount)
            .ok_or("insufficient active power")?;
        let one = self.one.checked_add(amount).ok_or("bowl one overflow")?;
        *self = Self {
            one,
            two: self.two,
            three,
        };
        Ok(())
    }

    pub fn burn(&mut self, amount: u32) -> Result<(), &'static str> {
        if amount > self.two / 2 {
            return Err("insufficient power to burn");
        }
        let three = self
            .three
            .checked_add(amount)
            .ok_or("bowl three overflow")?;
        *self = Self {
            one: self.one,
            two: self.two - 2 * amount,
            three,
        };
        Ok(())
    }
}
