//! The trained values, read in place: the file is part of the program, and Windows only loads the
//! pages in use, once for every stream.

#[repr(C, align(64))]
struct Aligned<T>(T);

static FILE: Aligned<[u8; 5_260_224]> = Aligned(*include_bytes!("../weights/deepfilternet3.bin"));

/// Values of a matrix: whole precision in the encoder, half precision in the two decoders.
#[derive(Clone, Copy)]
pub enum Values {
    Full(&'static [f32]),
    Half(&'static [u16]),
}

/// Matrix with `inputs` lines of `outputs` columns, stored by strips of 16 columns:
/// `[outputs / 16][inputs][16]`. The number of columns is rounded up to a multiple of 16.
#[derive(Clone, Copy)]
pub struct Matrix {
    pub inputs: usize,
    pub outputs: usize,
    pub values: Values,
}

/// Matrices of the same size, each for its own part of the input.
#[derive(Clone, Copy)]
pub struct Blocks {
    pub count: usize,
    all: Matrix,
}

impl Blocks {
    pub fn get(&self, i: usize) -> Matrix {
        let Matrix { inputs, outputs, values } = self.all;
        let size = inputs * outputs;
        let part = i * size..(i + 1) * size;
        let values = match values {
            Values::Full(x) => Values::Full(&x[part]),
            Values::Half(x) => Values::Half(&x[part]),
        };
        Matrix { inputs, outputs, values }
    }
}

/// Recurrent layer of 256 units: its three gates are one after the other in every matrix.
#[derive(Clone, Copy)]
pub struct Gru {
    pub input: Matrix,
    pub memory: Matrix,
    pub input_bias: &'static [f32],
    pub memory_bias: &'static [f32],
}

/// Reads the file from start to end. Every table starts on a multiple of 64 bytes.
pub struct Reader {
    rest: &'static [u8],
    /// Matrices are in half precision from here on.
    pub half: bool,
}

impl Reader {
    pub fn new() -> Self {
        Self { rest: &FILE.0, half: false }
    }

    fn table<T>(&mut self, len: usize) -> &'static [T] {
        let (table, rest) = self.rest.split_at((len * size_of::<T>()).next_multiple_of(64));
        self.rest = rest;
        // SAFETY: only called for `f32` and `u16`, which accept any bits. The file is aligned on 64
        // bytes and `split_at` has checked the length.
        unsafe { std::slice::from_raw_parts(table.as_ptr().cast(), len) }
    }

    /// `len` numbers, and the zeros which round them up to a multiple of 16.
    pub fn numbers(&mut self, len: usize) -> &'static [f32] {
        self.table(len.next_multiple_of(16))
    }

    fn values(&mut self, len: usize) -> Values {
        if self.half { Values::Half(self.table(len)) } else { Values::Full(self.table(len)) }
    }

    pub fn matrix(&mut self, inputs: usize, outputs: usize) -> Matrix {
        let outputs = outputs.next_multiple_of(16);
        Matrix { inputs, outputs, values: self.values(inputs * outputs) }
    }

    pub fn blocks(&mut self, count: usize, inputs: usize, outputs: usize) -> Blocks {
        let outputs = outputs.next_multiple_of(16);
        Blocks { count, all: Matrix { inputs, outputs, values: self.values(count * inputs * outputs) } }
    }

    pub fn gru(&mut self) -> Gru {
        Gru {
            input: self.matrix(256, 768),
            memory: self.matrix(256, 768),
            input_bias: self.numbers(768),
            memory_bias: self.numbers(768),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.rest.is_empty()
    }
}
