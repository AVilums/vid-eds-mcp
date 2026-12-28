use super::*;

#[test]
fn actions_have_independent_access_checks() {
    static SCHEMA: LazyLock<Value> = LazyLock::new(|| Value::Null);
    const FIRST: Tool<bool> = Tool {
        name: "first",
        description: "First action",
        access: Access::Action(|first| *first),
        schema: &SCHEMA,
        run: |_, _| Ok(json_result(json!({"ok":true}))),
    };
    const SECOND: Tool<bool> = Tool {
        name: "second",
        access: Access::Action(|first| !first),
        ..FIRST
    };

    for (first, allowed, denied) in [(true, "first", "second"), (false, "second", "first")] {
        let registry = Registry::new(first, &[FIRST, SECOND]);
        let list = registry.list();
        let tools = list["tools"].as_array().unwrap();
        assert_eq!(tools.len(), 1);
        assert_eq!(tools[0]["name"], allowed);
        assert_eq!(tools[0]["annotations"]["readOnlyHint"], false);
        let result = registry.call(&json!({"name": allowed})).unwrap();
        assert_eq!(result["structuredContent"]["ok"], true);
        assert_eq!(registry.call(&json!({"name": denied})), Err("Unknown tool"));
    }
}

#[test]
fn execute_action_visibility_and_dispatch_follow_each_switch() {
    for mask in 0..8 {
        let registry = crate::tools::registry(crate::config::Settings {
            drafts_enabled: mask & 1 != 0,
            validation_enabled: mask & 2 != 0,
            deletion_enabled: mask & 4 != 0,
            ..Default::default()
        });
        let list = registry.list();
        let tools = list["tools"].as_array().unwrap();
        let listed = tools.iter().any(|tool| tool["name"] == "execute_action");
        assert_eq!(listed, mask != 0, "switches {mask:03b}");

        // Empty arguments exercise dispatch without authorizing any action.
        let call = registry.call(&json!({"name":"execute_action"}));
        if listed {
            assert_eq!(call.unwrap()["isError"], true);
        } else {
            assert_eq!(call, Err("Unknown tool"));
        }
    }
}
