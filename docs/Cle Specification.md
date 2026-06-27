# The Cle Programming Language
Bla bla bla introduction
This spec is mad unfinished, but what info is there is correct.  



## Top-Level Program Organization
A cle program consists of one or more cle packages, each of which consists of one or more code modules.  

A package defines one code library, importable by other packages, and zero or more executables.  
A package is defined by a package name, an author name and a semver version.  
These must be passed to the compiler, along with a source directory, by the build system.  
All .cle files contained in the source directory are part of the package and will be included in the compilation.  

A module is a .cle source file. It defines and optionally exports code symbols.  
Modules can import other modules to refer to their exported symbols.  
Dependencies between modules may not be cyclical.  

Packages can import other packages.  
All symbols export by the modules in the imported package are made available to the importing package.  
Dependencies between packages may not be cyclical.  




## Types
### Base Types
#### Never
The never type represents the result of computations that will never finish.  
It is the type of infinite loops, return, break and continue expressions, as well as functions that won't return.  

#### Unit
The unit type has a single value. All values of unit type are interchangable with each other.  
It is the type of expressions that don't produce any meaningful value, such as loops and function calls that don't return anything.  

#### Boolean Type
The boolean type has 2 values, true and false.  
It is the type of comparisions and logical expressions.  

#### Integer Types
| Bits | Unsigned | Signed |
| ---- | -------- | ------ |
| 8 | u8 | i8 |
| 16 | u16 | i16 |
| 32 | u32 | i32 |
| 64 | u64 | i32 |
| size | usize | isize |
| ptr | uptr | iptr |

The `size` and `ptr` types have different sizes depending on the target architecture:
Size types are large enough such that isize can hold the size in bytes of any object.  
Ptr types are large enough such that any pointer can be converted to them and back without loosing any information.  
Both size and ptr types are at least 16 bits in size.  

The explicitly sized integer types (u8, u16, u32, u64, i8, i16, i32, i64) are referred to as the `basic` integer types.  
The architecture-dependent integer types (usize, uptr, isize, iptr) are referred to as the `special` integer types.  

Signed integer types use two's complement representation.  

### Derived Types
#### Pointer Types
Everyone knows what a pointer type is.  
Pointer types can be mutable or immutable.  

#### Array Types
An array type represents a list of zero or more objects of the base type, whose size is known at compile time.  

#### Slice Types
A slice type represents a list of zero or more objects of the base type, whose size is not known at compile time.  
Being unsized, values of slice type can not be stored in local or static variables.  
They are usually used in the form of a pointer to slice, which automatically includes an extra usize to store the length.  

#### Function Types
Function addresses can be stored in variables and passed around like any other value.  
The type of such a value is a function type, defined by the number and types of its parameters, and the return type.  



## Implicit Type Conversions
Under certain circumstances, a value of type A may be implicitly converted to a value of type B.  
This is possible in the following conditions:
- A and B are the same type
- A can coerce into some type c, and c can coerce into type B
- A is the never type
- A and B are basic integer types, and B can represent all values of A
- A is an integer type, B is a special integer type of sign x, and x16 can represent all values of A
- A is a pointer to array of X, and B is a pointer to slice of X
- A is a pointer to X, and B is a pointer to slice of X
- A is a pointer to X, and B is a pointer to slice of u8
- A is a mutable pointer to X, and B is an immutable pointer to X


## Binary Operations on Integers
Binary operations on integers, such as addition, are defined even when the two sides of the operand have different integer types.  
For this purpose, binary mathematical operations are interpreted as consisting of a `base value`, the left hand side, 
and a `modifier`, the right hand side, which is applied to the base value.  
By this logic, the type of a binary expression is always the same as the type of the left hand side.  

Operations on integers are defined as wrapping (modular arithmetic) for both unsigned and signed types.  
When an integer y of type B is added to an integer x of type A (x + y), there are two possible cases:
- y is also a valid value of type A
- y is not a valid value of type A

In the first case, the result of the addition is obviously the same as though y had been of type A.  
In the second case, the result is less clear.  
Cle defines it by the underlying mathematical principles:
Adding a number y to a number x, is the same as adding 1 to x, y times.  
Since adding 1 is defined for all integer types, additions between any two integer types A and B are well-defined.  
This includes the case where A is unsigned and B is signed, as adding a negative number y to a number x is equivalent to
subtracting 1, abs(y) times.  
The same logic trivially holds for subtraction.  

Mutiplying x by y, then, is defined as adding x to 0, y times.  
Since addition is well-defined for any two integer types, multiplication is likewise.  


TODO figure out how exactly this works for division
Division, however, requires both operands to be the same integer type.  


It so happens that, in the case of addition, subtraction and multiplication, these rules are equivalent
to simply lossly converting y to A, and then doing the operation, which is the most efficient implementation.  


### Addition
As described, the operands of an addition operation may be any two integer types.  
The result has the type of the left hand side.  

### Subtraction
As described, the operands of a subtraction operation may be any two integer types.  
The result has the type of the left hand side.  

### Multiplication
As described, the operands of a multiplication operation may be any two integer types.  
The result has the type of the left hand side.  

### Division
The operands of a division operation must be the same integer type.  

### Bit Shifts
The operands of a bit shift may be any two integer types.  
The result has the type of the left hand side.  
Note that, for the regular shift operators ('<<', '>>'), the shift count is not truncated.  
Shifting by y is equivalent to shifting by 1, y times.  
The compiler may have to insert extra conditions and branches to guarantee the correct result.  
When this causes performance issues, the truncating shift operators ('<<&', '>>&') can be used instead.  

### Bitwise Operations
The binary bitwise operations ('&', '|', '^') require both operands to be basic integer types of the same size,
or the same special integer type.

### Comparisions
The operands of a comparision operation ('==', '!=', '<', '>', '<=', '>=') may be any two integer types.  
The result is mathematically correct.  
