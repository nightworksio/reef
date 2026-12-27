# MCP

`reef mcp` lets a coding assistant use Reef as a person at the command line
does: find a key, see where it is used, add a text properly instead of writing
it into the code, and run the checks ([SPEC §4.12](../../SPEC.md)). It speaks
the Model Context Protocol over its input and output.

## What is whose

The protocol is Lunarlight's (`lunarlight-mcp`): its revisions, its sessions,
its limits and what a message may say. So is the loop that serves it over a
program's input and output, which is asked for (LUNARLIGHT-ADDITIONS.md).
Reef's are the tools, what they say, and the settings that open them.

## What an assistant may do

| Tool | What it does | Unless the project says otherwise |
|---|---|---|
| search | finds keys by words in a key, a source or a translation | on |
| show | a message, where it stands, where the code uses it and what is known of it | on |
| check | runs the checks, and explains what failed | on |
| add | adds a key that is not there, with its source text | on |
| translate | has the project's engines translate, which may cost money | off |

A tool that is off is not listed, so an assistant does not try it. None
changes or removes a key or a text that is there.
