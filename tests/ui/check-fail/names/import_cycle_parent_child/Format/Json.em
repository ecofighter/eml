import Format

pub number : Int -> <Panic> String
number n = Format.quote (show n)
