use super::{take_interpreter, take_mode};
use pretty_assertions::assert_eq;

#[test]
fn emacs_names_a_mode_between_its_marks() {
    let expected = [
        ("# -*- python -*-", Some("python")),
        ("/* -*-C++-*- */", Some("C++")),
        ("# -*- mode: ruby; coding: utf-8 -*-", Some("ruby")),
        ("# -*- coding: utf-8; Mode:sh -*-", Some("sh")),
        ("# -*- coding: utf-8 -*-", None),
        ("# -*- mode: -*-", None),
        ("# -*-  -*-", None),
        ("# -*- python", None),
        ("-*-", None),
    ];
    for (line, mode) in expected {
        assert_eq!(take_mode(line), mode, "{line}");
    }
}

#[test]
fn vim_names_a_type_among_its_settings() {
    let expected = [
        ("# vim: ft=sh", Some("sh")),
        ("# vim:filetype=sh", Some("sh")),
        ("# vim: syntax=sh", Some("sh")),
        ("# vim: syn=sh", Some("sh")),
        ("# vi: ft=sh", Some("sh")),
        ("# ex: ft=sh", Some("sh")),
        ("# vim: set ts=4 ft=sh sw=4:", Some("sh")),
        ("/* vim: setlocal et ft=c: */", Some("c")),
        ("# vim:ts=4:ft=sh:", Some("sh")),
        ("# vim>=800: ft=sh", Some("sh")),
        ("vim: ft=yaml.ansible", Some("yaml")),
        ("xin chào vim: ft=sh", Some("sh")),
        // The marker must follow a space.
        ("#vim: ft=sh", None),
        ("# neovim: ft=sh", None),
        ("# vim ft=sh", None),
        ("# vim: ft=", None),
        ("# vim: shift=sh", None),
        ("# vim:", None),
    ];
    for (line, mode) in expected {
        assert_eq!(take_mode(line), mode, "{line}");
    }
}

#[test]
fn an_interpreter_has_no_path_and_no_version() {
    let expected = [
        ("#!/bin/sh", Some("sh")),
        ("#! /usr/local/bin/python3.12 -u", Some("python")),
        ("#!/usr/bin/env node", Some("node")),
        ("#!/usr/bin/env -S -i A=b deno run", Some("deno")),
        ("#!/usr/bin/env lua5.4", Some("lua")),
        ("#!/usr/bin/env /opt/bin/ruby", Some("ruby")),
        ("#!/usr/bin/env", None),
        ("#!", None),
        ("# !/bin/sh", None),
        (" #!/bin/sh", None),
    ];
    for (line, interpreter) in expected {
        assert_eq!(take_interpreter(line), interpreter, "{line}");
    }
}
