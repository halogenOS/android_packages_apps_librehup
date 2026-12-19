// SPDX-FileCopyrightText: The halogenOS Project
// SPDX-License-Identifier: GPL-3.0-only
package org.halogenos.librehup

internal class TemplatedAppJsonWriter(override val json: TemplatedAppJsonContext) : TemplatedAppTemplateJson {
    fun screenJson(wrapper: TemplateWrapper): String {
        val depth = wrapper.screenStackDepth
        require(depth <= UByte.MAX_VALUE.toInt()) { "The templated app has $depth screens, more than the host counts" }
        return wireJson {
            obj {
                field("screen_id", wrapper.id)
                field("stack_depth", depth)
                field("template") { template(wrapper.template) }
            }
        }
    }

    fun tripJson(trip: Trip): String = wireJson { trip(trip) }

    fun alertJson(alert: Alert): String =
        wireJson {
            obj {
                field("id", alert.id)
                field("title", requiredText(alert.title, "an alert"))
                field("subtitle", text(alert.subtitle))
                icon("icon", alert.icon)
                actions("actions", alert.actions)
                field("duration_millis", alert.timeoutMillis)
            }
        }

    fun suggestionsJson(suggestions: List<Suggestion>, tapOf: (Suggestion) -> Tap): String =
        wireJson {
            array(suggestions) { suggestion ->
                val id = json.ids.take()
                json.targets.taps[id] = tapOf(suggestion)
                obj {
                    field("id", suggestion.identifier)
                    field("title", requiredText(suggestion.title, "a suggestion"))
                    field("subtitle", text(suggestion.subtitle))
                    icon("icon", suggestion.icon)
                    field("action", id.value)
                }
            }
        }
}
