# The Cle Programming Language


## Packages and Modules
At the highest level, Cle programs are organized into the unit of 'packages'.  
A package is roughly equivalent to what other languages call libraries, crates, or (i dunno):  
A collection of source files that form an independently compilable and distributable part of a program.  
Each package defines and exports a set of public symbols.  
A package can depend on another package, making its public symbols available for import.  
Package dependencies may not be directly or indirectly recursive; they must form a directed acyclic graph.  


A package is identified by an author, a name and a version, which must be passed to the compiler.  
The author and name fields follow the same rules as Cle identifiers, and should by convention be in snake_case.  
The version is a semver field consisting of a major, minor and patch number. Pre-release suffixes are not permitted.  
The compiler must also be passed the path to the 'root directory' of the package.  
All files that are in the root directoy or subdirectories thereof are part of the package and will be included in the compilation.  


Each source file in a package defines a unit called a 'module'.  
In fact, since there is no other way to define a new module than to create a new source file,  
the two are essentially equivalent.  
The name of the module is its filename.  
A module defines and exports a set of public symbols that can be imported by other modules in the same package or a dependant package.  
A module also defines private symbols, which cannot be accessed outside of it.  
