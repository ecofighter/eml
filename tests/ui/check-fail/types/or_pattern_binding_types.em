-- E2001: the alternatives of an or-pattern bind `n` to values of different types.
data Value = | Number Int | Text String

describe : Value -> String
describe v = match v with
  | Number n | Text n -> "value"
