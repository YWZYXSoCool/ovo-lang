use std::cell::RefCell;
use std::rc::Rc;

#[derive(Clone)]
pub enum Value {
    Unit,
    Int(i64),
    Float(f64),
    Bool(bool),
    Str(Rc<str>),
    Array(Rc<RefCell<Vec<Value>>>),
    Struct(Rc<RefCell<StructObj>>),
    Enum(Rc<EnumObj>),
}

pub struct StructObj {
    pub type_name: String,
    pub fields: Vec<Value>,
}

pub struct EnumObj {
    pub type_name: String,
    pub variant: String,
    pub payload: Vec<Value>,
}

impl Value {
    pub fn display(&self) -> String {
        self.render(false)
    }

    fn render(&self, nested: bool) -> String {
        match self {
            Value::Unit => "()".to_string(),
            Value::Int(value) => value.to_string(),
            Value::Float(value) => value.to_string(),
            Value::Bool(value) => value.to_string(),
            Value::Str(text) => {
                if nested {
                    format!("{:?}", text.as_ref())
                } else {
                    text.to_string()
                }
            }
            Value::Array(items) => {
                let borrowed = items.borrow();
                let parts: Vec<String> = borrowed.iter().map(|item| item.render(true)).collect();
                format!("[{}]", parts.join(", "))
            }
            Value::Struct(object) => {
                let borrowed = object.borrow();
                let parts: Vec<String> = borrowed
                    .fields
                    .iter()
                    .map(|field| field.render(true))
                    .collect();
                format!("{}({})", borrowed.type_name, parts.join(", "))
            }
            Value::Enum(object) => {
                if object.payload.is_empty() {
                    format!("{}.{}", object.type_name, object.variant)
                } else {
                    let parts: Vec<String> = object
                        .payload
                        .iter()
                        .map(|value| value.render(true))
                        .collect();
                    format!(
                        "{}.{}({})",
                        object.type_name,
                        object.variant,
                        parts.join(", ")
                    )
                }
            }
        }
    }
}
