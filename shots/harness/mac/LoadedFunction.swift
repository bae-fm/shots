import Darwin

/// A C function that a library of the process exports and that Swift code
/// cannot call by its name, because the SDK declares it in no header or marks
/// it obsolete.
enum LoadedFunction {
    /// The function that the loaded libraries export as `name`, or nil when
    /// none exports it. `type` is its `@convention(c)` type, which nothing
    /// checks against the function.
    static func named<Function>(
        _ name: String,
        as type: Function.Type
    ) -> Function? {
        // `RTLD_DEFAULT`, which Swift does not import: each loaded library.
        let everyLibrary = UnsafeMutableRawPointer(bitPattern: -2)
        return dlsym(everyLibrary, name).map { unsafeBitCast($0, to: type) }
    }
}
