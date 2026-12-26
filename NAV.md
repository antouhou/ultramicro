# Navigation quick guide

## Activation rules

When thinking what widget does and how it handles navigation, consider this:

Some widgets, like buttons, are very straightforward: a button press focuses it, pressing activate button on 
it triggers some action, pressing directional button again focuses the next widget in that direction. 

But even slightly different widgets, such as sliders or dropdowns, behave very differently. 

Take a slider for example: it needs to capture left and right presses. When you focus a slider, pressing left and right 
on it starts adjusting the values right away. Making it manually activatable introduces unnecessary friction for the user.
But then, you need to navigate away to the left and right: for that you need to deactivate the slider first. Which is what
pressing activate button on it does. Why not cancel button? Because when user just scrolled through a menu and landed on
a slider, a natural instant is that "Cancel" button would exit the menu/go back to the previous menu.

When implementing navigation for a widget, ask yourself:
- What is the least amount of friction for the user?
- What user would intuitively expect in a given context for each button?

## Preventing navigation

If you have a confirmation dialog open, just add it to the root and disable the rest of subtrees: 
```Rust
scene.set_enabled(menu, false)?;
scene.set_visible(popup, true)?;
scene.focus(no)?;
```
