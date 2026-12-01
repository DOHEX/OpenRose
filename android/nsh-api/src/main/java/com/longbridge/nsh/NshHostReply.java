package com.longbridge.nsh;

/** Compile-time stand-in for NSH 0.7.2's {@code NshHostReply}; see {@link NshView}. */
public final class NshHostReply {
    private NshHostReply() {}

    public void resolve(Object value) {
        throw new UnsupportedOperationException("compile-time stub");
    }

    public void reject(String message) {
        throw new UnsupportedOperationException("compile-time stub");
    }
}
